//! The change relay keeps relaying through a LISTEN session that went silent and through notifications this server can't read.

use crate::changes::constants::SQLBUILD_STORE_HOST;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::broadcast;

use crate::api::tests::changes_helpers::{notify_change, silencing_proxy};
use crate::api::tests::test_types::ChangeRelayTestCase;
use crate::changes::models::ChangeMessage;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::main::listen_changes::listen_changes;
use dagnet_store::store::main::relay_changes::relay_changes;

#[test]
fn given_a_silent_listen_session_or_an_unreadable_notification_when_relaying_then_later_changes_still_reach_observers()
 {
    let test_cases = [
        ChangeRelayTestCase {
            description: "a LISTEN session whose connection went silent",
            payloads: &[],
            silence_listener: true,
            expected_relay_running: true,
        },
        ChangeRelayTestCase {
            description: "a notification from a newer server this one can't read",
            payloads: &[
                r#"{"TopicFromANewerServer":{"location_id":"0"}}"#,
                "not JSON",
            ],
            silence_listener: false,
            expected_relay_running: true,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Postgres)
                .await
                .expect("isolated store");
            migrate_store(&fixture.store).await.expect("migrate");
            let proxy = silencing_proxy(&fixture.store).await;
            let listener = listen_changes((&proxy.pool, SQLBUILD_STORE_HOST.prefix))
                .await
                .expect("listen through the proxy");
            let (sender, mut observed) = broadcast::channel(64);
            let relaying = tokio::spawn(relay_changes(
                fixture.store.clone(),
                (Some(listener), sender),
                (
                    (Duration::from_millis(200), Duration::from_millis(500)),
                    ChangeMessage::Resync,
                ),
            ));
            proxy
                .silence
                .send(test_case.silence_listener)
                .expect("silence the listener's flow");
            for payload in test_case.payloads {
                notify_change(&fixture.store, payload).await;
            }
            let resync = tokio::time::timeout(Duration::from_secs(10), observed.recv())
                .await
                .map(Result::ok);
            assert_eq!(
                resync,
                Ok(Some(ChangeMessage::Resync)),
                "{}: observers refetch",
                test_case.description
            );
            tokio::time::sleep(Duration::from_secs(3)).await;
            let observed = observed.resubscribe();
            notify_change(
                &fixture.store,
                &serde_json::to_string(&ChangeMessage::CredentialsChanged).expect("payload"),
            )
            .await;
            let later = tokio::time::timeout(
                Duration::from_secs(10),
                futures_util::stream::unfold(observed, |mut observed| async move {
                    observed
                        .recv()
                        .await
                        .ok()
                        .map(|message| (message, observed))
                })
                .filter(|message| std::future::ready(*message != ChangeMessage::Resync))
                .boxed()
                .next(),
            )
            .await;
            assert_eq!(
                (later, !relaying.is_finished()),
                (
                    Ok(Some(ChangeMessage::CredentialsChanged)),
                    test_case.expected_relay_running
                ),
                "{}: a later change reaches observers",
                test_case.description
            );
            relaying.abort();
            proxy.task.abort();
            proxy.pool.close().await;
            close_test_store(fixture).await;
        });
    }
}
