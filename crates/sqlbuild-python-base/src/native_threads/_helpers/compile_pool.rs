//! The compile pool shared by model compilation and planning, started on first use.

use std::sync::OnceLock;

use rayon::{ThreadPool, ThreadPoolBuildError, ThreadPoolBuilder};
use sqlbuild_analysis::compiler::main::compile_workers::compile_workers;

use crate::native_threads::constants::WORKER_STACK_BYTES;

static POOL: OnceLock<Result<ThreadPool, ThreadPoolBuildError>> = OnceLock::new();

pub(crate) fn compile_pool() -> &'static Result<ThreadPool, ThreadPoolBuildError> {
    POOL.get_or_init(|| {
        ThreadPoolBuilder::new()
            .num_threads(compile_workers())
            .stack_size(WORKER_STACK_BYTES)
            .thread_name(|index| format!("sqlbuild-model-prepass-{index}"))
            .build()
    })
}
