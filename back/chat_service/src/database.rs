use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

//Async pgpool connector to
pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(5)//Maybe temporary
        .connect(database_url)
        .await
}
