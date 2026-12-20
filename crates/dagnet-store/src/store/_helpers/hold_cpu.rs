//! Process CPU time during a writer hold, sampled only for store tests.

use std::time::Duration;

use crate::store::testing::HOLD_CPU;

/// Note this process's CPU time as a writer takes the lock, when the current task records holds' CPU time.
pub(crate) fn note_lock_taken() {
    let _ = HOLD_CPU.try_with(|cpu| cpu.set((process_cpu(), cpu.get().1)));
}

/// Record the CPU time this process used since the current task's writer took the lock, as it commits or is stopped.
pub(crate) fn note_hold_cpu() {
    let _ = HOLD_CPU.try_with(|cpu| {
        let (taken, most) = cpu.get();
        let used: Option<Duration> = taken.zip(process_cpu()).map(|(taken, now)| now - taken);
        cpu.set((None, most.max(used)));
    });
}

/// The user and system CPU time every thread of this process has used, `None` when the platform doesn't report it.
fn process_cpu() -> Option<Duration> {
    #[cfg(unix)]
    {
        let now = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
        Some(Duration::new(
            u64::try_from(now.tv_sec).unwrap_or_default(),
            u32::try_from(now.tv_nsec).unwrap_or_default(),
        ))
    }
    #[cfg(windows)]
    {
        dagnet_process::cpu_time::main::process_cpu_time::process_cpu_time()
    }
    #[cfg(not(any(unix, windows)))]
    None
}
