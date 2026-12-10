//! How a command says a declaration does not exist on its target.

/// `not on this target (only prod)` for a declaration whose `targets` are `declared`.
pub fn off_target_reason(declared: &[String]) -> String {
    format!("not on this target (only {})", declared.join(", "))
}
