//! Whether a declaration's `targets` leaves out the target a command runs on.

/// Whether `declared` names targets and `target` is not among them; a declaration without `targets`, or a command without a target, is on target.
pub fn off_target(declared: &[String], target: Option<&str>) -> bool {
    target.is_some_and(|target| !declared.is_empty() && !declared.iter().any(|name| name == target))
}
