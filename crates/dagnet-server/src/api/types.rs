//! Typed OIDC endpoints, and ID tokens that keep every claim for the configured groups claim.

use openidconnect::{EndpointMaybeSet, EndpointNotSet, EndpointSet};

pub type OidcClient = openidconnect::core::CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

pub type OidcIdToken = openidconnect::IdToken<
    crate::api::models::OidcExtraClaims,
    openidconnect::core::CoreGenderClaim,
    openidconnect::core::CoreJweContentEncryptionAlgorithm,
    openidconnect::core::CoreJwsSigningAlgorithm,
>;

/// Host redaction for refusal messages before they reach the server log.
pub type RedactText = fn(&str) -> String;

/// Read the location, target and compiler release from the host's snapshot.
pub type SnapshotMetadata<T> = fn(&T) -> (uuid::Uuid, &str, &str);

/// A host holds the target watched until the stream drops. It owns the topic names and the view grant over its current nodes.
pub trait ChangeWatch: Sized + Send + Sync + 'static {
    type Topic: std::fmt::Debug + Clone + Send + Sync + 'static;
    type Cache: Clone + Send + Sync + 'static;
    fn watch(
        cache: &Self::Cache,
        scope: (uuid::Uuid, &str),
    ) -> impl Future<
        Output = Result<
            (
                tokio::sync::broadcast::Receiver<crate::api::models::NodeStatusUpdate>,
                Self,
            ),
            dagnet_store::store::errors::ControlError,
        >,
    > + Send;
    fn authorize_listing(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, uuid::Uuid),
        scope: (uuid::Uuid, &str),
        role: crate::api::models::DefaultRole,
    ) -> impl Future<
        Output = Result<
            dagnet_store::store::models::ControlTransaction,
            dagnet_store::store::errors::ControlError,
        >,
    > + Send;
    fn visible_topic(topic: Self::Topic, location_id: uuid::Uuid, person: bool) -> Option<String>;
    fn holds_view(
        store: &dagnet_store::store::models::ControlStore,
        principal: uuid::Uuid,
        scope: (uuid::Uuid, &str),
        role: crate::api::models::DefaultRole,
    ) -> impl Future<Output = Result<bool, dagnet_store::store::errors::ControlError>> + Send;
}

/// Only heartbeat and start reports may use the reserved token lookup.
pub trait WorkerTokenRead: Clone + Send + Sync + 'static {
    fn authenticate(
        &self,
        token: &str,
    ) -> impl Future<
        Output = Result<
            Option<dagnet_auth::credentials::models::TokenIdentity>,
            dagnet_store::store::errors::ControlError,
        >,
    > + Send;
}

/// The host supplies the running version, scheduler mode and its retention policies.
pub trait ServerConfiguration: Clone + Send + Sync + 'static {
    type LocationState: serde::de::DeserializeOwned + serde::Serialize + Send + Sync;
    type RunFailure: serde::de::DeserializeOwned + serde::Serialize + Send + Sync;
    type PersonAccess: serde::Serialize + Send + Sync;
    fn bootstrap(
        self,
        store: &dagnet_store::store::models::ControlStore,
        principal: uuid::Uuid,
        default_role: crate::api::models::DefaultRole,
    ) -> impl Future<
        Output = Result<
            (String, Option<Self::PersonAccess>),
            dagnet_store::store::errors::ControlError,
        >,
    > + Send;
    fn settings(
        self,
        store: &dagnet_store::store::models::ControlStore,
        login_mode: crate::api::models::LoginMode,
        installation: crate::health::models::InstallationRecord,
    ) -> crate::api::models::ServerSettings;
}

/// The host authorizes each read and queues work against its current publication.
pub trait RepublishHost: Send + Sync + 'static {
    fn request_republish(
        store: &dagnet_store::store::models::ControlStore,
        caller: (
            &dagnet_auth::credentials::models::AuditContext,
            Option<uuid::Uuid>,
        ),
        scope: (uuid::Uuid, &str),
        request: &crate::platform::models::PersonWorkRequest,
    ) -> impl Future<Output = Result<bool, dagnet_store::store::errors::ControlError>> + Send;
    fn read_republish(
        store: &dagnet_store::store::models::ControlStore,
        caller: (
            &dagnet_auth::credentials::models::AuditContext,
            Option<uuid::Uuid>,
        ),
        scope: (uuid::Uuid, &str, uuid::Uuid),
        wait: u64,
    ) -> impl Future<
        Output = Result<
            Option<crate::platform::models::RepublishStatus>,
            dagnet_store::store::errors::ControlError,
        >,
    > + Send;
}
