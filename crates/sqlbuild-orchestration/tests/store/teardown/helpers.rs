//! Read the disposable PostgreSQL server's catalog after a test store is gone.

pub(super) async fn databases_named(name: &str) -> i64 {
    let url = std::env::var("SQLBUILD_TEST_CONTROL_POSTGRES_URL").expect(
        "PostgreSQL integration requires the disposable database harness; run make test-native",
    );
    let admin = sqlx_postgres::PgPool::connect(&url)
        .await
        .expect("connect to test PostgreSQL");
    let count: i64 = sqlx_core::query_scalar::query_scalar(
        "SELECT count(*) FROM pg_database WHERE datname = $1",
    )
    .bind(name)
    .fetch_one(&admin)
    .await
    .expect("count databases");
    admin.close().await;
    count
}
