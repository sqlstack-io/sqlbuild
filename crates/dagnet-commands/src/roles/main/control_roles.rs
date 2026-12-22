use dagnet_store::store::errors::ControlError;
use dagnet_store::writer_summary::main::writer_summaries::writer_summaries;
use tokio::sync::watch;
use tokio::task::JoinSet;
/// The roles of a control process and the switch that stops them, with the decoded-snapshot cache that its API and scheduler share sized to `snapshot_cache` and summarized in the log, and its contended control database writes summarized each minute, until the switch turns.
pub fn control_roles<F: Future<Output = ()> + Send + 'static>(
    snapshot_cache: impl FnOnce(watch::Receiver<bool>) -> F,
) -> (JoinSet<Result<(), ControlError>>, watch::Sender<bool>) {
    let (stop, shutdown) = watch::channel(false);
    let summaries = snapshot_cache(shutdown.clone());
    let writers = writer_summaries(shutdown);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        tokio::join!(summaries, writers);
        Ok(())
    });
    (tasks, stop)
}
