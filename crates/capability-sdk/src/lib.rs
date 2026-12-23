//! # capability-sdk — guest-side SDK for Grundyoke capability components
//!
//! A capability repository depends on this crate (by git) and nothing else
//! from Grundyoke. It generates guest bindings for `grundy:capability@1.0.0`
//! from the WIT owned by the `capability` crate, and adds thin, bounded
//! readers and writers over the host's input and output handles.
//!
//! Components receive typed handles only; they never receive object-store,
//! network, or database credentials. Build with
//! `--target wasm32-unknown-unknown`, wrap with `wasm-tools component new`,
//! and publish with `grundyctl` (see `docs/runbooks/components/capabilities.md`).
//!
//! Export a component with
//! `capability_sdk::export!(MyComponent with_types_in capability_sdk);`.

wit_bindgen::generate!({
    path: "../capability/wit/capability-v1.wit",
    world: "component",
    pub_export_macro: true,
});

pub use exports::grundy::capability::guest::{
    Component, ComponentContext, ConfigEntry, Failure, Guest, GuestComponent, Input, Invocation,
    Outcome,
};
pub use grundy::capability::host::{ErrorCode, HostError, InputHandle, LogField, LogLevel, OutputHandle};

pub const ABI: &str = "grundy:capability@1.0.0";
const IO_CHUNK_BYTES: u32 = 64 * 1024;

pub struct InputReader {
    input: Input,
    offset: u64,
    last_failure: Option<Failure>,
}

impl InputReader {
    pub fn new(input: Input) -> Self {
        Self {
            input,
            offset: 0,
            last_failure: None,
        }
    }

    pub fn contract(&self) -> &str {
        &self.input.contract
    }

    pub fn size_bytes(&self) -> u64 {
        self.input.size_bytes
    }

    pub fn read_chunk(&mut self, maximum_bytes: u32) -> Result<Vec<u8>, Failure> {
        if maximum_bytes == 0 {
            return Err(failure(
                "invalid_argument",
                "read size must be positive",
                false,
            ));
        }
        let bytes = grundy::capability::host::read(self.input.handle, self.offset, maximum_bytes)
            .map_err(Failure::from)?;
        self.offset = self
            .offset
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| failure("input_offset_overflow", "input offset overflowed", false))?;
        Ok(bytes)
    }

    pub fn read_to_end(&mut self, maximum_bytes: usize) -> Result<Vec<u8>, Failure> {
        let declared = usize::try_from(self.input.size_bytes)
            .map_err(|_| failure("input_too_large", "input size exceeds this guest", false))?;
        if declared > maximum_bytes {
            return Err(failure(
                "input_too_large",
                "input exceeds the component limit",
                false,
            ));
        }
        let mut bytes = Vec::with_capacity(declared);
        loop {
            let remaining = maximum_bytes.saturating_sub(bytes.len());
            if remaining == 0 && self.offset < self.input.size_bytes {
                return Err(failure(
                    "input_too_large",
                    "input exceeds the component limit",
                    false,
                ));
            }
            let chunk_limit =
                IO_CHUNK_BYTES.min(u32::try_from(remaining.max(1)).unwrap_or(u32::MAX));
            let chunk = self.read_chunk(chunk_limit)?;
            if chunk.is_empty() {
                break;
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    /// Returns the capability failure behind the most recent [`std::io::Read`]
    /// failure, if there was one.
    ///
    /// Streaming parsers generally traffic in `std::io::Error`. Keeping the
    /// original host failure here lets a component preserve its retry
    /// disposition instead of flattening an object-store I/O failure into an
    /// invalid-document error.
    pub fn take_failure(&mut self) -> Option<Failure> {
        self.last_failure.take()
    }
}

impl std::io::Read for InputReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let maximum_bytes = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let chunk = match self.read_chunk(maximum_bytes) {
            Ok(chunk) => chunk,
            Err(error) => {
                self.last_failure = Some(error);
                return Err(std::io::Error::other("capability host input read failed"));
            }
        };
        if chunk.len() > buffer.len() {
            self.last_failure = Some(failure(
                "host_read_contract",
                "the capability host returned more bytes than requested",
                false,
            ));
            return Err(std::io::Error::other(
                "capability host exceeded the requested read size",
            ));
        }
        buffer[..chunk.len()].copy_from_slice(&chunk);
        Ok(chunk.len())
    }
}

pub struct OutputWriter {
    handle: OutputHandle,
    finished: bool,
}

impl OutputWriter {
    pub fn create(contract: &str) -> Result<Self, Failure> {
        let handle = grundy::capability::host::create_output(contract).map_err(Failure::from)?;
        Ok(Self {
            handle,
            finished: false,
        })
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if self.finished {
            return Err(failure(
                "output_finished",
                "cannot write a finalized output",
                false,
            ));
        }
        for chunk in bytes.chunks(IO_CHUNK_BYTES as usize) {
            grundy::capability::host::write(self.handle, chunk).map_err(Failure::from)?;
        }
        Ok(())
    }

    pub fn finish(mut self, emitted_records: u64) -> Result<(), Failure> {
        grundy::capability::host::finish(self.handle, emitted_records).map_err(Failure::from)?;
        self.finished = true;
        Ok(())
    }
}

pub fn emit_progress(completed: u64, total: Option<u64>, unit: &str) -> Result<(), Failure> {
    grundy::capability::host::emit_progress(completed, total, unit).map_err(Failure::from)
}

pub fn log(level: LogLevel, message: &str, fields: &[LogField]) -> Result<(), Failure> {
    grundy::capability::host::log(level, message, fields).map_err(Failure::from)
}

pub fn monotonic_milliseconds() -> Result<u64, Failure> {
    grundy::capability::host::monotonic_milliseconds().map_err(Failure::from)
}

pub fn configuration<'a>(configuration: &'a [ConfigEntry], key: &str) -> Option<&'a str> {
    configuration
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.value.as_str())
}

pub fn failure(code: impl Into<String>, message: impl Into<String>, retryable: bool) -> Failure {
    Failure {
        code: code.into(),
        message: message.into(),
        retryable,
    }
}

impl From<HostError> for Failure {
    fn from(error: HostError) -> Self {
        let code = match error.code {
            ErrorCode::PermissionDenied => "host_permission_denied",
            ErrorCode::InvalidHandle => "host_invalid_handle",
            ErrorCode::InvalidArgument => "host_invalid_argument",
            ErrorCode::LimitExceeded => "host_limit_exceeded",
            ErrorCode::Io => "host_io",
        };
        failure(code, error.message, matches!(error.code, ErrorCode::Io))
    }
}
