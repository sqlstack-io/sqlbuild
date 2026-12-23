//! SQLBuild's answers to the shared bindings' host lookups.

use pyo3::exceptions::PyImportError;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;

/// The executor entry a shared binding names, such as `CommandOutputRecord`.
pub(crate) fn sqlbuild_entry<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    let entry: ExecutorHost = match name {
        "CaptureAlreadyExistsError" => ExecutorHost::CaptureAlreadyExistsError,
        "CaptureByteCounts" => ExecutorHost::CaptureByteCounts,
        "CaptureInventory" => ExecutorHost::CaptureInventory,
        "CaptureInventoryItem" => ExecutorHost::CaptureInventoryItem,
        "CaptureMetadata" => ExecutorHost::CaptureMetadata,
        "CaptureNotFoundError" => ExecutorHost::CaptureNotFoundError,
        "CaptureStateError" => ExecutorHost::CaptureStateError,
        "CommandOutputCaptureSummary" => ExecutorHost::CommandOutputCaptureSummary,
        "CommandOutputRecord" => ExecutorHost::CommandOutputRecord,
        "CommandOutputStream" => ExecutorHost::CommandOutputStream,
        "CommandOutputValidationError" => ExecutorHost::CommandOutputValidationError,
        "ComputeLogMetadataError" => ExecutorHost::ComputeLogMetadataError,
        "ComputeLogPathError" => ExecutorHost::ComputeLogPathError,
        "ComputeLogReadChunk" => ExecutorHost::ComputeLogReadChunk,
        "ComputeLogStream" => ExecutorHost::ComputeLogStream,
        "DiagnosticLog" => ExecutorHost::DiagnosticLog,
        "DiagnosticLogToJson" => ExecutorHost::DiagnosticLogToJson,
        "FinalCaptureMetadata" => ExecutorHost::FinalCaptureMetadata,
        "InvalidCaptureIdError" => ExecutorHost::InvalidCaptureIdError,
        "InvalidComputeLogCursorError" => ExecutorHost::InvalidComputeLogCursorError,
        "InvalidComputeLogLimitError" => ExecutorHost::InvalidComputeLogLimitError,
        "ObservabilityValidationError" => ExecutorHost::ObservabilityValidationError,
        "OutputCaptureInputError" => ExecutorHost::OutputCaptureInputError,
        "OutputRecordPriority" => ExecutorHost::OutputRecordPriority,
        "PruneResult" => ExecutorHost::PruneResult,
        "SqlPrivateRecordMarker" => ExecutorHost::SqlPrivateRecordMarker,
        _ => {
            return Err(PyImportError::new_err(format!(
                "SQLBuild has no host entry for the shared binding name '{name}'"
            )));
        }
    };
    host_entry(py, entry)
}
