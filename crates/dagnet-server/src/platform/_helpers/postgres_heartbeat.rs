use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::json;
use uuid::Uuid;

use crate::api::models::ChangeMessage;
use crate::health::constants::LOCATION_SILENCE_SECONDS;
use crate::platform::constants::{
    PLAN_PROGRESS_SILENCE_SECONDS, REPUBLISH_PROGRESS_SILENCE_SECONDS, WORK_PROGRESS_INTERVAL,
};
use crate::platform::types::HeartbeatReport;
use dagnet_store::store::errors::ControlError;
pub(crate) async fn refresh<R: HeartbeatReport>(
    pool: &dagnet_store::store::models::PostgresStore,
    location_id: Uuid,
    report: &R,
    clock: fn() -> Option<chrono::DateTime<chrono::Utc>>,
) -> Result<(i64, bool), ControlError> {
    let now = clock();
    let message = ChangeMessage::Changed {
        location_id,
        target_hash: sha256_hex(report.target().as_bytes()),
        topic: R::topic(),
    };
    Ok(sqlx_core::query_as::query_as(
        &"WITH active AS (SELECT location_id FROM {prefix}locations WHERE location_id=$2 AND archived_at IS NULL FOR SHARE), \
         cutoff AS (SELECT COALESCE($4, statement_timestamp()) - $7 * interval '1 second' AS since), \
         silence AS (SELECT since FROM cutoff WHERE NOT EXISTS \
         (SELECT 1 FROM {prefix}writer_holds WHERE singleton=1 AND ended_at >= since) \
         AND NOT EXISTS (SELECT 1 FROM pg_locks l JOIN pg_stat_activity a ON a.pid=l.pid \
         WHERE l.locktype='advisory' AND l.granted AND l.classid::bigint=$8 AND l.objid::bigint=$9 AND l.objsubid=2 \
         AND l.database=(SELECT oid FROM pg_database WHERE datname=current_database()) AND clock_timestamp()-a.xact_start > $10 * interval '1 second')), \
         overdue AS (SELECT 1 FROM {prefix}location_work w WHERE w.location_id=$2 AND w.target=$3 AND w.completed_at IS NULL \
         AND w.expires_at>COALESCE($4, statement_timestamp()) AND w.last_progress_at IS NOT NULL AND (\
         (w.request_json->'work'->>'kind'='plan' AND w.last_progress_at<COALESCE($4, statement_timestamp())-$11 * interval '1 second') OR \
         (w.request_json->'work'->>'kind'='republish' AND w.last_progress_at<COALESCE($4, statement_timestamp())-$12 * interval '1 second')) LIMIT 1), \
         refreshed AS (INSERT INTO {prefix}location_instances AS i (instance_id, location_id, target, last_seen_at, health_json, target_silent_before) \
         SELECT $1, location_id, $3, COALESCE($4, statement_timestamp()), $5, \
         CASE WHEN NOT EXISTS (SELECT 1 FROM {prefix}location_instances WHERE location_id=$2 AND target=$3 AND last_seen_at>=(SELECT since FROM cutoff)) \
         THEN (SELECT since FROM silence) END FROM active WHERE NOT EXISTS (SELECT 1 FROM overdue) \
         ON CONFLICT (instance_id) DO UPDATE SET last_seen_at=GREATEST(i.last_seen_at, excluded.last_seen_at), health_json=excluded.health_json, \
         target_silent_before=GREATEST(i.target_silent_before,excluded.target_silent_before), \
         last_silence_at=CASE WHEN i.last_seen_at < (SELECT since FROM cutoff) AND EXISTS (SELECT 1 FROM silence) \
         THEN excluded.last_seen_at ELSE i.last_silence_at END \
         WHERE i.location_id=excluded.location_id AND i.target=excluded.target \
         AND i.health_json->>'event_id' <> excluded.health_json->>'event_id' RETURNING instance_id) \
         SELECT COUNT(pg_notify('{prefix}changes_' || md5(current_schema()), $6)), EXISTS (SELECT 1 FROM overdue) FROM refreshed".replace("{prefix}",pool.host.prefix),
    ).bind(report.session_id()).bind(location_id).bind(report.target()).bind(now).bind(json!(report)).bind(json!(message).to_string())
     .bind(LOCATION_SILENCE_SECONDS).bind(i64::from(pool.host.writer_lock.0)).bind(i64::from(pool.host.writer_lock.1)).bind(WORK_PROGRESS_INTERVAL.as_secs_f64())
     .bind(PLAN_PROGRESS_SILENCE_SECONDS).bind(REPUBLISH_PROGRESS_SILENCE_SECONDS).fetch_one(&pool.pool).await?)
}
