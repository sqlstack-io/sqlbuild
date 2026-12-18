//! Take the reason the delta compile was ruled out, if any.

use crate::compile_context::_helpers::delta;
use sqlbuild_core::full_compile::models::FullCompile;

/// Take the reason the delta compile was ruled out, if any.
#[inline]
pub fn take_delta_unsupported() -> Option<FullCompile> {
    delta::take_delta_unsupported()
}
