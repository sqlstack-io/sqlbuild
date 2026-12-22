//! Size native compile pools for the process's CPU allowance.

/// Retain the four-worker default when the platform cannot report parallelism.
pub fn compile_workers() -> usize {
    std::thread::available_parallelism().map_or(4, |cores| cores.get().min(8))
}
