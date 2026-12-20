//! Names and numbers shared by the launching and the recovering scheduler.

/// Keep inherited claim ownership away from standard IO and the runtime's usual low descriptors.
#[cfg(unix)]
pub(crate) const CLAIM_FD: i32 = 198;

/// libproc's vnode-with-path flavour for one descriptor, absent from the libc bindings.
#[cfg(target_os = "macos")]
pub(crate) const PROC_PIDFDVNODEPATHINFO: i32 = 2;
