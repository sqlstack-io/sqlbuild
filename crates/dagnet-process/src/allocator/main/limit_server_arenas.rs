//! Keep glibc from retaining a separate heap for each busy server thread.

/// Apply the server default before starting threads, leaving explicit glibc settings alone.
#[cfg_attr(all(target_os = "linux", target_env = "gnu"), allow(unsafe_code))]
pub fn limit_server_arenas() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if std::env::var_os("MALLOC_ARENA_MAX").is_none()
        && !std::env::var_os("GLIBC_TUNABLES").is_some_and(|settings| {
            settings
                .as_encoded_bytes()
                .split(|byte| *byte == b':')
                .any(|entry| entry.starts_with(b"glibc.malloc.arena_max="))
        })
    {
        // SAFETY: glibc accepts a positive arena count. The server calls this before starting its runtime threads.
        unsafe { libc::mallopt(libc::M_ARENA_MAX, 2) };
    }
}
