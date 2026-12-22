use chrono::{DateTime, Utc};
use dagnet_auth::access::models::{NewServiceAccount, ServiceAccountSummary};
use dagnet_auth::credentials::models::{CredentialScope, IssuedToken};
use dagnet_server::runs::models::RerunRequest;
use dagnet_server::scheduler::models::TriggerChange;
use std::collections::BTreeSet;
use uuid::Uuid;
/// Privileged local operations require direct ownership of the control database.
pub enum ControlAdmin<J, W> {
    CreateLocation(String),
    CreatePrincipal(String),
    BootstrapUser(String),
    Token(TokenAdmin),
    SetPassword(Uuid, String),
    GrantAdmin(Uuid),
    ServiceAccount(ServiceAccountAdmin),
    Request(ControlRequest<J, W>),
}

/// Changes to a host's jobs, runs, triggers or locations use its project policy.
pub enum ControlRequest<J, W> {
    RequestJobRun(J),
    Rerun(RerunRequest),
    RequestLocationWork(W),
    LocationWork(Uuid),
    CancelRun {
        event_id: Uuid,
        run_id: Uuid,
        reason: String,
        force: bool,
    },
    /// A lost run's warehouse statements confirmed stopped, clearing the nodes it blocks.
    ConfirmStopped {
        run_id: Uuid,
        reason: String,
    },
    ChangeTrigger {
        event_id: Uuid,
        trigger_id: Uuid,
        change: TriggerChange,
        reason: String,
    },
}

/// The location token commands.
#[derive(Debug)]
pub enum TokenAdmin {
    Issue(CredentialScope, DateTime<Utc>),
    Revoke(Uuid),
    /// The token to replace, and the minutes it keeps working.
    Rotate(Uuid, i64),
}

/// The service account commands, which name accounts rather than numbering them.
pub enum ServiceAccountAdmin {
    /// A new account, with the key read from `--key-from-env` when one is imported.
    Create {
        request: NewServiceAccount,
        key: Option<String>,
    },
    Rotate {
        name: String,
        overlap_minutes: i64,
    },
    SetDisabled {
        name: String,
        disabled: bool,
    },
    List,
}

/// What an admin command did or read; it may hold a secret, so it has no `Debug`.
pub enum AdminDone<R> {
    Bootstrapped {
        id: Uuid,
        name: String,
    },
    LocationCreated {
        id: Uuid,
        name: String,
    },
    PrincipalCreated {
        id: Uuid,
        name: String,
    },
    PasswordSet {
        id: Uuid,
        name: String,
    },
    AdminGranted {
        id: Uuid,
        name: String,
    },
    TokenIssued {
        token: IssuedToken,
        location: String,
    },
    TokenRotated {
        replaced: Uuid,
        token: IssuedToken,
    },
    TokenRevoked {
        id: Uuid,
        revoked: bool,
    },
    RunQueued {
        run_id: Uuid,
        job: String,
        target: String,
        applied: bool,
    },
    RerunQueued {
        run_id: Uuid,
        source: Uuid,
        applied: bool,
    },
    CheckRequested {
        request_id: Uuid,
        location: String,
        target: String,
        applied: bool,
    },
    WorkRead {
        request_id: Uuid,
        record: Option<Box<R>>,
        now: DateTime<Utc>,
    },
    CancelRequested {
        event_id: Uuid,
        run_id: Uuid,
        applied: bool,
        forced: bool,
    },
    /// The nodes a confirmation cleared; `applied` is false when the run was already confirmed.
    StoppedConfirmed {
        run_id: Uuid,
        applied: bool,
        node_keys: BTreeSet<String>,
    },
    TriggerChanged {
        event_id: Uuid,
        trigger_id: Uuid,
        change: TriggerChange,
        applied: bool,
    },
    /// `key` is absent when the operator imported their own.
    AccountCreated {
        account: ServiceAccountSummary,
        key: Option<String>,
    },
    KeyRotated {
        account: ServiceAccountSummary,
        key: String,
    },
    AccountSwitched {
        account: ServiceAccountSummary,
        disabled: bool,
    },
    AccountsListed(Vec<ServiceAccountSummary>),
}

/// Never prints an imported key, so a debug log can't leak it.
impl std::fmt::Debug for ServiceAccountAdmin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Create { request, key } => formatter
                .debug_struct("Create")
                .field("request", request)
                .field("key", &key.as_ref().map(|_| "[redacted]"))
                .finish(),
            Self::Rotate {
                name,
                overlap_minutes,
            } => formatter
                .debug_struct("Rotate")
                .field("name", name)
                .field("overlap_minutes", overlap_minutes)
                .finish(),
            Self::SetDisabled { name, disabled } => formatter
                .debug_struct("SetDisabled")
                .field("name", name)
                .field("disabled", disabled)
                .finish(),
            Self::List => formatter.write_str("List"),
        }
    }
}
