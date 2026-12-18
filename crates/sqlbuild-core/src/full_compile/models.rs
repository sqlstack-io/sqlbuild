//! Named reasons a compile runs over the whole project.

/// Whether the edit, the invocation or the stored state needs a full compile, or a delta compile gave up on an edit it should have handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullCompileCause {
    /// A change, a setting or the previous compile needs the whole project compiled.
    Expected,
    /// The delta compile should have handled the edit but gave up.
    Unexpected,
}

/// One named reason to compile the whole project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullCompileReason {
    /// The fixed name the compile JSON records.
    pub name: &'static str,
    /// What the compile says; `{}` stands for this compile's detail, such as a path.
    pub text: &'static str,
    pub cause: FullCompileCause,
}

impl FullCompileReason {
    /// A reason a change, a setting or the previous compile gives.
    #[must_use]
    pub const fn expected(name: &'static str, text: &'static str) -> Self {
        Self {
            name,
            text,
            cause: FullCompileCause::Expected,
        }
    }

    /// A reason the delta compile gives up on an edit it should have handled.
    #[must_use]
    pub const fn unexpected(name: &'static str, text: &'static str) -> Self {
        Self {
            name,
            text,
            cause: FullCompileCause::Unexpected,
        }
    }
}

/// A reason with this compile's detail, such as the file or error it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullCompile {
    pub reason: FullCompileReason,
    pub detail: Option<String>,
}

impl From<FullCompileReason> for FullCompile {
    fn from(reason: FullCompileReason) -> Self {
        Self {
            reason,
            detail: None,
        }
    }
}
