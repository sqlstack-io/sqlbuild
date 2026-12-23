use crate::liveness::models::Liveness;
use dagnet_store::store::models::ControlStore;

/// The server's liveness, reading through one reserved connection beside its pool.
pub(crate) fn server_liveness(store: &ControlStore) -> Liveness {
    Liveness {
        store: store.clone(),
        reads: dagnet_server::health::main::reserved_reads::reserved_reads(store),
    }
}
