//! Many failing locations, the installation that observes them and the failing-location events recorded.

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Publish `count` more locations whose latest load failed, numbered from `first`.
pub(crate) async fn failing_locations(store: &ControlStore, (first, count): (usize, usize)) {
    for index in first..first + count {
        let location = create_location(store, &format!("orders_{index:03}"), "test-admin")
            .await
            .expect("location");
        publish_snapshot(store, &snapshot(location))
            .await
            .expect("publish");
        let session_id = Uuid::now_v7();
        for health in [
            LocationHealth::Heartbeat {},
            LocationHealth::CompileFailed {
                generation: 2,
                rules: None,
                error: Some("job loaders_job: path selectors require an explicit root".into()),
                git_revision: None,
                image_id: None,
            },
        ] {
            report_location_health(
                store,
                location,
                &LocationHealthReport {
                    event_id: Uuid::now_v7(),
                    session_id,
                    target: "development".into(),
                    health,
                },
            )
            .await
            .expect("report");
        }
    }
}

/// The installation's ID.
pub(crate) async fn installation(store: &ControlStore) -> Uuid {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT installation_id FROM sqb_installation",
        Vec::new(),
    )
    .await
    .expect("installation");
    commit(transaction).await.expect("commit");
    rows[0]["installation_id"]
        .as_str()
        .and_then(|id| id.parse::<Uuid>().ok())
        .expect("an installation")
}

/// The failing-location events recorded so far.
pub(crate) async fn failing_events(store: &ControlStore) -> usize {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, events) = query(
        transaction,
        "SELECT event_id FROM recall_events WHERE event_type=$1",
        vec![Parameter::Text("platform_location_failing".into())],
    )
    .await
    .expect("events");
    commit(transaction).await.expect("commit");
    events.len()
}
