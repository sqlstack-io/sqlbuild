//! Hand bytes a compute log capture accepted to Recall and the run output, in capture order.

use dagnet_server::run_output::main::forward_output::forward_output as forward_run_output;
use dagnet_server::run_output::models::OutputStream;
use pyo3::prelude::{Bound, PyAny};

use crate::recall::constants::{DIAGNOSTICS_STREAM_INDEX, STDOUT_STREAM_INDEX};
use crate::recall::main::_forward_diagnostic::forward_diagnostic;
use crate::recall::main::_forward_output::forward_output;
use crate::recall::models::RecallLifecycleSink;

/// Hand bytes a compute log capture accepted to Recall and the run output, in capture order.
pub fn accept_output(
    sink: Option<&Bound<'_, PyAny>>,
    invocation_id: &str,
    stream: usize,
    data: &[u8],
) {
    let recall: Option<Bound<'_, RecallLifecycleSink>> = if let Some(sink) = sink
        && let Ok(recall) = sink.cast::<RecallLifecycleSink>()
    {
        Some(recall.clone())
    } else {
        None
    };
    let session = recall.as_ref().map(|recall| recall.get().session.as_ref());
    if stream != DIAGNOSTICS_STREAM_INDEX {
        forward_output(session, invocation_id, (stream, data));
        forward_run_output(
            if stream == STDOUT_STREAM_INDEX {
                OutputStream::Stdout
            } else {
                OutputStream::Stderr
            },
            data,
        );
        return;
    }
    if let Ok(line) = std::str::from_utf8(data) {
        forward_diagnostic(session, invocation_id, line.trim_end_matches('\n'));
    }
}
