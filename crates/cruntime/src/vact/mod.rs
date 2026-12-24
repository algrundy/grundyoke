//! # Vact component host
//!
//! Runs released capability components (`grundy:capability@1.0.0`) for CPM. CPM has
//! already authorized the call and pinned the exact release and input; this
//! module only loads, verifies, and executes them.
//!
//! ## Reused implementations
//!
//! - WIT and generated Wasmtime bindings: `capability` (feature `host`).
//! - Release, descriptor, digest, and limit types: `capability::release`.
//! - Host functions, signature and digest checks, and the compiled cache:
//!   ported from Valle's `vworker` (see each submodule).
//!
//! ## Control flow for one call
//!
//! 1. [`VactHost::acquire`] waits for one of `execution_slots`. Nothing is
//!    read or compiled before a slot is held, so queued calls cost no memory
//!    beyond their future.
//! 2. [`VactHost::run`] refuses an input larger than `max_input_bytes` before
//!    opening it (the guest ABI buffers whole inputs), then reads and verifies
//!    the input digest.
//! 3. The compiled component comes from a byte-bounded LRU keyed by artifact
//!    and WIT digest. On a miss, one compile runs at a time; the component and
//!    WIT files are re-verified against the signed descriptor first.
//! 4. Every call gets a fresh `Store` and guest instance: `start`, `process`,
//!    `shutdown`, then the store is dropped. Fuel, memory, output bytes, and a
//!    wall-clock timeout bound the call.
//!
//! ## State
//!
//! The engine, linker, compiled cache, and counters are process-lifetime and
//! not durable. Losing them only costs a recompile.

mod cache;
mod host;
mod release;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, ensure};
use capability::host::ComponentPre;
use capability::host::exports::grundy::capability::guest as abi_guest;
use capability::host::grundy::capability::host as abi_host;
use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use wasmtime::component::{HasSelf, Linker};
use wasmtime::{Engine, Store, StoreLimitsBuilder};

pub use capability::ABI;
pub use capability::release::{
    ComponentDescriptor, ComponentId, ComponentRelease, ComponentVersion, ContentDigest,
    ContractId, HostCapability, IndexEntry, InvocationLimits, ObjectRef, SourceIndex,
    validate_token,
};
pub use release::{
    Keyring, MAX_RELEASE_OBJECT_BYTES, VerifiedRelease, blake3, fingerprint, label, listed_release,
    parse_label, read_capped, verify_bytes, verify_index, verify_release,
};

/// One finalized guest output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentOutput {
    pub contract: ContractId,
    pub bytes: bytes::Bytes,
    pub emitted_records: u64,
}

/// A guest or host failure reported for one invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFailure {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

use cache::CompiledCache;
use host::{HostState, failure};

const FUEL_YIELD_INTERVAL: u64 = 10_000;

/// Limits applied when a release declares no tighter defaults.
pub const DEFAULT_LIMITS: InvocationLimits = InvocationLimits {
    maximum_memory_bytes: 64 * 1024 * 1024,
    maximum_fuel: 20_000_000_000,
    timeout_ms: 30_000,
    maximum_output_bytes: 8 * 1024 * 1024,
};

#[derive(Debug, Clone)]
pub struct HostConfig {
    /// Calls allowed to load, compile, or execute at once.
    pub execution_slots: usize,
    /// Upper bound on the summed artifact size of cached compiled components.
    pub compiled_cache_bytes: u64,
    /// Inputs above this size are refused before they are opened.
    pub max_input_bytes: u64,
    /// Host ceiling. A descriptor's defaults may only tighten it.
    pub limits: InvocationLimits,
}

pub struct VactHost {
    engine: Engine,
    linker: Linker<HostState>,
    compiled: Mutex<CompiledCache<ComponentPre<HostState>>>,
    compile_lock: tokio::sync::Mutex<()>,
    slots: Arc<Semaphore>,
    counters: Arc<Counters>,
    config: HostConfig,
}

#[derive(Default)]
struct Counters {
    active: AtomicUsize,
    peak_active: AtomicUsize,
    waiting: AtomicUsize,
    finished: AtomicU64,
    compiled_hits: AtomicU64,
    compiled_misses: AtomicU64,
}

/// Proof that the caller holds an execution slot. Dropping it frees the slot.
pub struct Slot {
    _permit: OwnedSemaphorePermit,
    counters: Arc<Counters>,
    /// Calls executing when this slot was granted, including this one.
    pub active_at_start: usize,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.counters.active.fetch_sub(1, Ordering::SeqCst);
        self.counters.finished.fetch_add(1, Ordering::SeqCst);
    }
}

/// An input CPM has pinned. The digest and size are re-verified on read.
pub struct InputArtifact {
    pub path: PathBuf,
    pub digest: ContentDigest,
    pub size_bytes: u64,
    pub contract: ContractId,
}

pub struct Invocation<'a> {
    pub descriptor: &'a ComponentDescriptor,
    pub component_path: &'a Path,
    pub wit_path: &'a Path,
    pub input: InputArtifact,
    pub job_id: String,
    pub execution_id: String,
    pub trace_id: String,
    pub binding_id: String,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheUse {
    Hit,
    Miss,
}

impl CacheUse {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hit => "hit",
            Self::Miss => "miss",
        }
    }
}

pub struct Completed {
    pub outputs: Vec<ComponentOutput>,
    pub compiled_cache: CacheUse,
    pub fuel_consumed: u64,
    pub limits: InvocationLimits,
}

#[derive(Debug, Serialize)]
pub struct HostStats {
    pub execution_slots: usize,
    pub active: usize,
    pub peak_active: usize,
    pub waiting: usize,
    pub finished: u64,
    pub compiled_hits: u64,
    pub compiled_misses: u64,
    pub compiled_entries: usize,
    pub compiled_bytes: u64,
    pub compiled_cache_bytes: u64,
    pub max_input_bytes: u64,
}

impl VactHost {
    pub fn new(config: HostConfig) -> anyhow::Result<Self> {
        ensure!(
            config.execution_slots > 0,
            "execution slots must be positive"
        );
        ensure!(
            config.compiled_cache_bytes > 0,
            "compiled cache size must be positive"
        );
        ensure!(config.max_input_bytes > 0, "input cap must be positive");
        config.limits.validate()?;
        let mut wasm = wasmtime::Config::new();
        wasm.wasm_component_model(true);
        wasm.consume_fuel(true);
        // Compiles are rare (one per artifact, single-flight). Serial
        // compilation avoids a process-lifetime thread pool sized to the CPU.
        wasm.parallel_compilation(false);
        let engine = Engine::new(&wasm)?;
        let mut linker = Linker::new(&engine);
        capability::host::Component::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)
            .map_err(anyhow::Error::from)
            .context("link the grundy:capability host interface")?;
        Ok(Self {
            engine,
            linker,
            compiled: Mutex::new(CompiledCache::new(config.compiled_cache_bytes)),
            compile_lock: tokio::sync::Mutex::new(()),
            slots: Arc::new(Semaphore::new(config.execution_slots)),
            counters: Arc::default(),
            config,
        })
    }

    pub fn config(&self) -> &HostConfig {
        &self.config
    }

    /// Compiles and link-checks verified component bytes without caching
    /// them. Registration uses this to refuse components this host cannot
    /// instantiate.
    pub fn check_component(&self, bytes: &[u8]) -> anyhow::Result<()> {
        prepare(&self.engine, &self.linker, bytes).map(drop)
    }

    pub async fn acquire(&self) -> Slot {
        self.counters.waiting.fetch_add(1, Ordering::SeqCst);
        let permit = Arc::clone(&self.slots)
            .acquire_owned()
            .await
            .expect("the execution semaphore is never closed");
        self.counters.waiting.fetch_sub(1, Ordering::SeqCst);
        let active = self.counters.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.counters
            .peak_active
            .fetch_max(active, Ordering::SeqCst);
        Slot {
            _permit: permit,
            counters: Arc::clone(&self.counters),
            active_at_start: active,
        }
    }

    pub fn stats(&self) -> HostStats {
        let compiled = self.compiled.lock().ok();
        HostStats {
            execution_slots: self.config.execution_slots,
            active: self.counters.active.load(Ordering::SeqCst),
            peak_active: self.counters.peak_active.load(Ordering::SeqCst),
            waiting: self.counters.waiting.load(Ordering::SeqCst),
            finished: self.counters.finished.load(Ordering::SeqCst),
            compiled_hits: self.counters.compiled_hits.load(Ordering::SeqCst),
            compiled_misses: self.counters.compiled_misses.load(Ordering::SeqCst),
            compiled_entries: compiled.as_ref().map_or(0, |cache| cache.len()),
            compiled_bytes: compiled.as_ref().map_or(0, |cache| cache.bytes()),
            compiled_cache_bytes: self.config.compiled_cache_bytes,
            max_input_bytes: self.config.max_input_bytes,
        }
    }

    /// Executes one authorized call in a fresh guest instance. The slot
    /// argument makes it impossible to load or compile without one.
    pub async fn run(
        &self,
        _slot: &Slot,
        call: Invocation<'_>,
    ) -> Result<Completed, ComponentFailure> {
        let descriptor = call.descriptor;
        let limits = self
            .config
            .limits
            .effective(descriptor.default_limits.as_ref());
        if !descriptor.accepts.contains(&call.input.contract) {
            return Err(failure(
                "unsupported_contract",
                format!(
                    "{} does not accept {}",
                    descriptor.component_id.as_str(),
                    call.input.contract.as_str()
                ),
            ));
        }
        if call.input.size_bytes > self.config.max_input_bytes {
            return Err(failure(
                "input_too_large",
                format!(
                    "input is {} bytes; this host buffers at most {} bytes per input",
                    call.input.size_bytes, self.config.max_input_bytes
                ),
            ));
        }
        let input = read_capped(&call.input.path, call.input.size_bytes)
            .and_then(|bytes| {
                verify_bytes(&bytes, &call.input.digest, call.input.size_bytes)?;
                Ok(bytes)
            })
            .map_err(|error| failure("input_changed", format!("{error:#}")))?;

        let (component, compiled_cache) = self
            .compiled(descriptor, call.component_path, call.wit_path)
            .await?;

        let memory = usize::try_from(limits.maximum_memory_bytes).map_err(|_| {
            failure(
                "invalid_invocation_limit",
                "memory limit exceeds the host address space",
            )
        })?;
        let mut store = Store::new(
            &self.engine,
            HostState::new(
                vec![input],
                descriptor.emits.clone(),
                descriptor.required_capabilities.clone(),
                limits.maximum_output_bytes,
                call.execution_id.clone(),
                StoreLimitsBuilder::new()
                    .memory_size(memory)
                    .trap_on_grow_failure(true)
                    .build(),
            ),
        );
        store.limiter(|state| &mut state.store_limits);
        store
            .set_fuel(limits.maximum_fuel)
            .and_then(|()| {
                store.fuel_async_yield_interval(Some(
                    limits.maximum_fuel.clamp(1, FUEL_YIELD_INTERVAL),
                ))
            })
            .map_err(|error| failure("invalid_invocation_limit", error.to_string()))?;

        let invocation = abi_guest::Invocation {
            job_id: call.job_id,
            execution_id: call.execution_id,
            trace_id: call.trace_id,
            inputs: vec![abi_guest::Input {
                handle: abi_host::InputHandle { value: 1 },
                contract: call.input.contract.as_str().to_owned(),
                size_bytes: call.input.size_bytes,
            }],
        };
        let context = abi_guest::ComponentContext {
            deployment_id: "grundyoke-local".into(),
            runner_id: "grundyoke".into(),
            binding_id: call.binding_id,
            replica: 0,
        };
        let timeout = Duration::from_millis(limits.timeout_ms);
        let outputs = tokio::time::timeout(timeout, async {
            let bindings = component
                .instantiate_async(&mut store)
                .await
                .map_err(|error| failure("component_instantiation_failed", error.to_string()))?;
            let guest = bindings.grundy_capability_guest();
            let resource = guest
                .call_start(&mut store, &context, &[])
                .await
                .map_err(runtime_failure)?
                .map_err(guest_failure)?;
            let outcome = guest
                .component()
                .call_process(&mut store, resource, &invocation)
                .await
                .map_err(runtime_failure)
                .and_then(|outcome| outcome.map_err(guest_failure));
            let shutdown = guest
                .component()
                .call_shutdown(&mut store, resource)
                .await
                .map_err(runtime_failure)
                .and_then(|shutdown| shutdown.map_err(guest_failure));
            let _ = resource.resource_drop_async(&mut store).await;
            let outcome = outcome?;
            shutdown?;
            let outputs = store.data_mut().finish_outputs()?;
            let emitted = outputs
                .iter()
                .map(|output| output.emitted_records)
                .try_fold(0_u64, u64::checked_add);
            if emitted != Some(outcome.emitted_records) {
                return Err(failure(
                    "invalid_component_outcome",
                    format!(
                        "component reported {} emitted records but its finished outputs contain {emitted:?}",
                        outcome.emitted_records
                    ),
                ));
            }
            Ok(outputs)
        })
        .await
        .map_err(|_| {
            failure(
                "invocation_timeout",
                format!("component exceeded its {} ms deadline", limits.timeout_ms),
            )
        })??;
        let fuel_consumed = limits
            .maximum_fuel
            .saturating_sub(store.get_fuel().unwrap_or(0));
        Ok(Completed {
            outputs,
            compiled_cache,
            fuel_consumed,
            limits,
        })
    }

    async fn compiled(
        &self,
        descriptor: &ComponentDescriptor,
        component_path: &Path,
        wit_path: &Path,
    ) -> Result<(Arc<ComponentPre<HostState>>, CacheUse), ComponentFailure> {
        let key = format!(
            "{}:{}",
            label(descriptor.artifact.digest()),
            label(descriptor.wit_contract.digest())
        );
        if let Some(hit) = self.cached(&key)? {
            return Ok((hit, CacheUse::Hit));
        }
        // One compile at a time. A call that waited here usually finds the
        // component the previous holder just compiled.
        let _compiling = self.compile_lock.lock().await;
        if let Some(hit) = self.cached(&key)? {
            return Ok((hit, CacheUse::Hit));
        }
        let wit = &descriptor.wit_contract;
        let artifact = &descriptor.artifact;
        let loaded = read_capped(wit_path, wit.size_bytes())
            .and_then(|bytes| verify_bytes(&bytes, wit.digest(), wit.size_bytes()).map(|()| bytes))
            .and_then(|bytes| {
                ensure!(
                    bytes == capability::WIT.as_bytes(),
                    "stored WIT contract does not match the host bindings"
                );
                read_capped(component_path, artifact.size_bytes())
            })
            .and_then(|bytes| {
                verify_bytes(&bytes, artifact.digest(), artifact.size_bytes()).map(|()| bytes)
            })
            .map_err(|error| failure("artifact_verification_failed", format!("{error:#}")))?;
        let engine = self.engine.clone();
        let linker = self.linker.clone();
        let component = tokio::task::spawn_blocking(move || prepare(&engine, &linker, &loaded))
            .await
            .map_err(|error| failure("compile_failed", error.to_string()))?
            .map_err(|error| failure("compile_failed", format!("{error:#}")))?;
        let component = Arc::new(component);
        self.compiled
            .lock()
            .map_err(|_| failure("compiled_cache_poisoned", "compiled cache lock poisoned"))?
            .insert(key, artifact.size_bytes(), Arc::clone(&component));
        self.counters.compiled_misses.fetch_add(1, Ordering::SeqCst);
        Ok((component, CacheUse::Miss))
    }

    fn cached(&self, key: &str) -> Result<Option<Arc<ComponentPre<HostState>>>, ComponentFailure> {
        let hit = self
            .compiled
            .lock()
            .map_err(|_| failure("compiled_cache_poisoned", "compiled cache lock poisoned"))?
            .get(key);
        if hit.is_some() {
            self.counters.compiled_hits.fetch_add(1, Ordering::SeqCst);
        }
        Ok(hit)
    }
}

fn prepare(
    engine: &Engine,
    linker: &Linker<HostState>,
    bytes: &[u8],
) -> anyhow::Result<ComponentPre<HostState>> {
    let component = wasmtime::component::Component::new(engine, bytes)
        .map_err(anyhow::Error::from)
        .context("compile the WebAssembly component")?;
    let instance = linker
        .instantiate_pre(&component)
        .map_err(anyhow::Error::from)
        .context("link the component against the grundy:capability host")?;
    ComponentPre::new(instance)
        .map_err(anyhow::Error::from)
        .context("component does not export grundy:capability/guest")
}

fn guest_failure(guest: abi_guest::Failure) -> ComponentFailure {
    ComponentFailure {
        code: guest.code,
        message: guest.message,
        retryable: guest.retryable,
    }
}

fn runtime_failure(error: wasmtime::Error) -> ComponentFailure {
    match error.downcast_ref::<wasmtime::Trap>() {
        Some(wasmtime::Trap::OutOfFuel) => failure(
            "fuel_exhausted",
            "component exhausted its invocation fuel allowance",
        ),
        Some(wasmtime::Trap::Interrupt) => failure(
            "invocation_interrupted",
            "component invocation was interrupted",
        ),
        _ => failure("component_trap", format!("{error:#}")),
    }
}
