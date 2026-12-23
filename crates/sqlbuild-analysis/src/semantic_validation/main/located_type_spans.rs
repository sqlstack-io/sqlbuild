//! Places for native cast and set-operation findings that carry no span, as Legacy placed them.

use crate::semantic_validation::_helpers::type_locations::located_spans;
use crate::semantic_validation::types::SpannedFinding;

/// Each `(code, message, span)` finding's span, a span-less type finding placed at its expression.
pub fn located_type_spans(
    sql: &str,
    dialect: &str,
    findings: &[SpannedFinding<'_>],
) -> Vec<Option<(usize, usize)>> {
    located_spans(sql, dialect, findings)
        .unwrap_or_else(|_| findings.iter().map(|(_, _, span)| *span).collect())
}
