//! Per-invocation host state for the `valle:vact/host` interface.
//!
//! Ported from Valle's `vworker/src/adapters/wasmtime.rs` (`HostState` and its
//! `abi_host::Host` implementation). Differences: one `HostState` lives for
//! exactly one invocation (Grundyoke never keeps resident guests), there are no
//! database clients, and logs go to stderr instead of `tracing`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use bytes::Bytes;
use vact_host_bindings::valle::vact::host as abi_host;
use valle_core::components::{ContractId, HostCapability};
use valle_core::runtime::{ComponentFailure, ComponentOutput};
use wasmtime::StoreLimits;

const MAXIMUM_LOG_MESSAGE_BYTES: usize = 8 * 1024;
const MAXIMUM_LOG_FIELDS: usize = 64;
const MAXIMUM_LOG_FIELD_KEY_BYTES: usize = 128;
const MAXIMUM_LOG_FIELD_VALUE_BYTES: usize = 2 * 1024;
const MAXIMUM_PROGRESS_UNIT_BYTES: usize = 128;

struct PendingOutput {
    contract: ContractId,
    bytes: Vec<u8>,
    emitted_records: Option<u64>,
}

pub(super) struct HostState {
    /// Input bytes, indexed by handle minus one. Only the inputs CPM pinned
    /// for this invocation are reachable.
    inputs: Vec<Vec<u8>>,
    outputs: BTreeMap<u32, PendingOutput>,
    next_output_handle: u32,
    output_bytes: u64,
    maximum_output_bytes: u64,
    allowed_outputs: BTreeSet<ContractId>,
    capabilities: BTreeSet<HostCapability>,
    started: Instant,
    execution_id: String,
    pub(super) store_limits: StoreLimits,
}

impl HostState {
    pub(super) fn new(
        inputs: Vec<Vec<u8>>,
        allowed_outputs: BTreeSet<ContractId>,
        capabilities: BTreeSet<HostCapability>,
        maximum_output_bytes: u64,
        execution_id: String,
        store_limits: StoreLimits,
    ) -> Self {
        Self {
            inputs,
            outputs: BTreeMap::new(),
            next_output_handle: 1,
            output_bytes: 0,
            maximum_output_bytes,
            allowed_outputs,
            capabilities,
            started: Instant::now(),
            execution_id,
            store_limits,
        }
    }

    fn require(&self, capability: HostCapability) -> Result<(), abi_host::HostError> {
        if self.capabilities.contains(&capability) {
            Ok(())
        } else {
            Err(host_error(
                abi_host::ErrorCode::PermissionDenied,
                format!("component was not granted {capability:?}"),
            ))
        }
    }

    pub(super) fn finish_outputs(&mut self) -> Result<Vec<ComponentOutput>, ComponentFailure> {
        std::mem::take(&mut self.outputs)
            .into_values()
            .map(|output| {
                let emitted_records = output.emitted_records.ok_or_else(|| {
                    failure(
                        "unfinished_output",
                        format!(
                            "component did not finish output {}",
                            output.contract.as_str()
                        ),
                    )
                })?;
                Ok(ComponentOutput {
                    contract: output.contract,
                    bytes: Bytes::from(output.bytes),
                    emitted_records,
                })
            })
            .collect()
    }
}

impl abi_host::Host for HostState {
    async fn read(
        &mut self,
        input: abi_host::InputHandle,
        offset: u64,
        maximum_bytes: u32,
    ) -> Result<Vec<u8>, abi_host::HostError> {
        self.require(HostCapability::ReadInputObject)?;
        if maximum_bytes == 0 {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "read size must be positive",
            ));
        }
        let index = input.value.checked_sub(1).ok_or_else(|| {
            host_error(abi_host::ErrorCode::InvalidHandle, "invalid input handle")
        })?;
        let input = self.inputs.get(index as usize).ok_or_else(|| {
            host_error(abi_host::ErrorCode::InvalidHandle, "invalid input handle")
        })?;
        let offset = usize::try_from(offset).map_err(|_| {
            host_error(
                abi_host::ErrorCode::InvalidArgument,
                "input offset exceeds the host address space",
            )
        })?;
        if offset > input.len() {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "input offset is beyond the end of the object",
            ));
        }
        let end = offset
            .saturating_add(maximum_bytes as usize)
            .min(input.len());
        Ok(input[offset..end].to_vec())
    }

    async fn create_output(
        &mut self,
        contract: String,
    ) -> Result<abi_host::OutputHandle, abi_host::HostError> {
        self.require(HostCapability::WriteOutputObject)?;
        let contract = ContractId::declared(contract)
            .map_err(|error| host_error(abi_host::ErrorCode::InvalidArgument, error.to_string()))?;
        if !self.allowed_outputs.contains(&contract) {
            return Err(host_error(
                abi_host::ErrorCode::PermissionDenied,
                format!("component is not authorized to emit {}", contract.as_str()),
            ));
        }
        let handle = self.next_output_handle;
        self.next_output_handle = self.next_output_handle.checked_add(1).ok_or_else(|| {
            host_error(
                abi_host::ErrorCode::LimitExceeded,
                "output handle space exhausted",
            )
        })?;
        self.outputs.insert(
            handle,
            PendingOutput {
                contract,
                bytes: Vec::new(),
                emitted_records: None,
            },
        );
        Ok(abi_host::OutputHandle { value: handle })
    }

    async fn write(
        &mut self,
        output: abi_host::OutputHandle,
        bytes: Vec<u8>,
    ) -> Result<(), abi_host::HostError> {
        self.require(HostCapability::WriteOutputObject)?;
        let pending = self.outputs.get_mut(&output.value).ok_or_else(|| {
            host_error(abi_host::ErrorCode::InvalidHandle, "invalid output handle")
        })?;
        if pending.emitted_records.is_some() {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "cannot write a finished output",
            ));
        }
        let new_total = self
            .output_bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| {
                host_error(
                    abi_host::ErrorCode::LimitExceeded,
                    "output byte count overflow",
                )
            })?;
        if new_total > self.maximum_output_bytes {
            return Err(host_error(
                abi_host::ErrorCode::LimitExceeded,
                format!(
                    "component output exceeds the {}-byte invocation limit",
                    self.maximum_output_bytes
                ),
            ));
        }
        pending.bytes.extend_from_slice(&bytes);
        self.output_bytes = new_total;
        Ok(())
    }

    async fn finish(
        &mut self,
        output: abi_host::OutputHandle,
        emitted_records: u64,
    ) -> Result<(), abi_host::HostError> {
        self.require(HostCapability::WriteOutputObject)?;
        let pending = self.outputs.get_mut(&output.value).ok_or_else(|| {
            host_error(abi_host::ErrorCode::InvalidHandle, "invalid output handle")
        })?;
        if pending.emitted_records.is_some() {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "output is already finished",
            ));
        }
        pending.emitted_records = Some(emitted_records);
        Ok(())
    }

    async fn emit_progress(
        &mut self,
        completed: u64,
        total: Option<u64>,
        unit: String,
    ) -> Result<(), abi_host::HostError> {
        self.require(HostCapability::EmitProgress)?;
        if unit.trim().is_empty() || unit.len() > MAXIMUM_PROGRESS_UNIT_BYTES {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "progress unit is empty or too long",
            ));
        }
        if total.is_some_and(|total| completed > total) {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "progress completed value exceeds total",
            ));
        }
        eprintln!(
            "component {}: progress {completed}/{} {unit}",
            self.execution_id,
            total.map_or_else(|| "?".to_owned(), |total| total.to_string())
        );
        Ok(())
    }

    async fn log(
        &mut self,
        level: abi_host::LogLevel,
        message: String,
        fields: Vec<abi_host::LogField>,
    ) -> Result<(), abi_host::HostError> {
        self.require(HostCapability::StructuredLog)?;
        if message.len() > MAXIMUM_LOG_MESSAGE_BYTES
            || fields.len() > MAXIMUM_LOG_FIELDS
            || fields.iter().any(|field| {
                field.key.is_empty()
                    || field.key.len() > MAXIMUM_LOG_FIELD_KEY_BYTES
                    || field.value.len() > MAXIMUM_LOG_FIELD_VALUE_BYTES
            })
        {
            return Err(host_error(
                abi_host::ErrorCode::InvalidArgument,
                "structured log message or fields exceed host limits",
            ));
        }
        let fields: Vec<_> = fields
            .iter()
            .map(|field| format!("{}={}", field.key, field.value))
            .collect();
        eprintln!(
            "component {} {level:?}: {message} {}",
            self.execution_id,
            fields.join(" ")
        );
        Ok(())
    }

    async fn monotonic_milliseconds(&mut self) -> Result<u64, abi_host::HostError> {
        self.require(HostCapability::MonotonicClock)?;
        self.started.elapsed().as_millis().try_into().map_err(|_| {
            host_error(
                abi_host::ErrorCode::LimitExceeded,
                "monotonic clock value overflow",
            )
        })
    }
}

fn host_error(code: abi_host::ErrorCode, message: impl Into<String>) -> abi_host::HostError {
    abi_host::HostError {
        code,
        message: message.into(),
    }
}

pub(super) fn failure(code: impl Into<String>, message: impl Into<String>) -> ComponentFailure {
    ComponentFailure {
        code: code.into(),
        message: message.into(),
        retryable: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abi_host::Host as _;

    fn state(capabilities: BTreeSet<HostCapability>, maximum_output_bytes: u64) -> HostState {
        HostState::new(
            vec![b"abcdef".to_vec()],
            BTreeSet::from([ContractId::declared("records.csv.json").unwrap()]),
            capabilities,
            maximum_output_bytes,
            "test".into(),
            StoreLimits::default(),
        )
    }

    #[tokio::test]
    async fn input_handles_require_the_read_grant_and_stay_in_scope() {
        let mut denied = state(BTreeSet::new(), 64);
        let error = denied
            .read(abi_host::InputHandle { value: 1 }, 0, 3)
            .await
            .expect_err("read without a grant must fail");
        assert_eq!(error.code, abi_host::ErrorCode::PermissionDenied);

        let mut allowed = state(BTreeSet::from([HostCapability::ReadInputObject]), 64);
        assert_eq!(
            allowed
                .read(abi_host::InputHandle { value: 1 }, 2, 3)
                .await
                .unwrap(),
            b"cde"
        );
        let error = allowed
            .read(abi_host::InputHandle { value: 2 }, 0, 3)
            .await
            .expect_err("a handle outside the pinned inputs must fail");
        assert_eq!(error.code, abi_host::ErrorCode::InvalidHandle);
    }

    #[tokio::test]
    async fn output_contracts_bytes_and_completion_are_enforced() {
        let mut state = state(BTreeSet::from([HostCapability::WriteOutputObject]), 3);
        let error = state
            .create_output("records.undeclared".into())
            .await
            .expect_err("undeclared output must fail");
        assert_eq!(error.code, abi_host::ErrorCode::PermissionDenied);

        let handle = state
            .create_output("records.csv.json".into())
            .await
            .unwrap();
        let error = state
            .write(handle, b"four".to_vec())
            .await
            .expect_err("oversized output must fail");
        assert_eq!(error.code, abi_host::ErrorCode::LimitExceeded);
        state.write(handle, b"ok".to_vec()).await.unwrap();
        assert_eq!(
            state.finish_outputs().unwrap_err().code,
            "unfinished_output"
        );
    }
}
