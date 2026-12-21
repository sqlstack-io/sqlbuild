use dagnet_store::store::models::ControlStore;
/// One extra connection shared by the server's probe, worker authentication and heartbeats.
pub(in crate::liveness) fn reserved_reads(store: &ControlStore) -> ControlStore {
    let ControlStore::Postgres(pool) = store else {
        return store.clone();
    };
    let reads = sqlx_postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx_core::query::query("SET statement_timeout = 5000")
                    .execute(connection)
                    .await?;
                Ok(())
            })
        })
        .connect_lazy_with((*pool.connect_options()).clone());
    ControlStore::Postgres(dagnet_store::store::models::PostgresStore {
        pool: reads,
        host: pool.host,
    })
}
