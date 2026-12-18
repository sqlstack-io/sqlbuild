//! Why this build refuses a store, and how to start a new one.

use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

pub(crate) enum Refusal {
    Newer {
        part: String,
        version: i64,
        current: i64,
    },
    OlderThanBaseline,
    Mismatch {
        part: String,
        version: i64,
    },
}

/// Why this build refuses a store, and how to start a new one.
pub(crate) fn refusal(
    store: &ControlStore,
    baseline_version: i64,
    refusal: Refusal,
) -> ControlError {
    let (scope, command) = recreate_command(store);
    let recreate = format!(
        "To start a new, empty store, which discards its run history{scope}, stop every \
         server using it and run: {command}"
    );
    ControlError::Schema(match refusal {
        Refusal::Newer {
            part,
            version,
            current,
        } => format!(
            "this control store's {part} is version {version}, newer than this build's \
             version {current}; upgrade this server to the release that last opened it or a later one"
        ),
        Refusal::OlderThanBaseline => format!(
            "this control store's schema is older than version {baseline_version}, the oldest \
             this build upgrades; open it once with an earlier release that still has the \
             migrations it needs, then with this one. {recreate}"
        ),
        Refusal::Mismatch { part, version } => format!(
            "this control store's {part} doesn't match this build's, although both are version \
             {version}; the build's schema changed without a migration. {recreate}"
        ),
    })
}

/// The scope of what recreating `store` discards, and the command that does it.
fn recreate_command(store: &ControlStore) -> (&'static str, String) {
    let quote = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    match store {
        ControlStore::Sqlite(path) => {
            let path = path.to_string_lossy();
            let command = format!(
                "rm -f {} {} {}",
                quote(&path),
                quote(&format!("{path}-wal")),
                quote(&format!("{path}-shm"))
            );
            ("", command)
        }
        ControlStore::Postgres(pool) => {
            let options = pool.connect_options();
            let host = options.get_socket().map_or_else(
                || options.get_host().to_owned(),
                |socket| socket.to_string_lossy().into_owned(),
            );
            let target = format!(
                "-h {} -p {} -U {} {}",
                quote(&host),
                options.get_port(),
                quote(options.get_username()),
                quote(options.get_database().unwrap_or(options.get_username()))
            );
            (
                " and everything else in that database",
                format!("dropdb {target} && createdb {target}"),
            )
        }
    }
}
