//! SQLBuild's control-store pool sizing.

/// The connections a server's default pool adds for each worker its launchers may run at once.
pub(crate) const POOL_CONNECTIONS_PER_WORKER: u32 = 2;

/// Notify every server watching a run's location that the run and its node statuses changed, as `NOTIFY` on SQLBuild's change channel; `$1` is the run.
pub(crate) const PROGRESS_NOTIFICATIONS: &str = "SELECT COUNT(pg_notify('sqb_changes_' || md5(current_schema()), \
    jsonb_build_object('Changed', jsonb_build_object('location_id', location_id, \
    'target_hash', encode(sha256(convert_to(target,'UTF8')),'hex'), 'topic', topic))::text)) AS notified \
    FROM sqb_runs CROSS JOIN (VALUES (jsonb_build_object('Run', $1::uuid)), (to_jsonb('NodeStatus'::text))) AS topics(topic) \
    WHERE run_id=$1";
