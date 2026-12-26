mod admin;
mod agents;
mod auth;
mod chat;

use axum::{http::StatusCode, response::{IntoResponse, Response}, routing::{get, post}, Router};
use sqlx::PgPool;

pub struct Error(pub StatusCode, pub &'static str);
pub type Result<T> = std::result::Result<T, Error>;

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, axum::Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error().is_some_and(|d| d.is_unique_violation()) {
            return Error(StatusCode::CONFLICT, "already exists");
        }
        eprintln!("database error: {e}");
        Error(StatusCode::INTERNAL_SERVER_ERROR, "internal error")
    }
}

#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let db = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    sqlx::migrate!("../migrations").run(&db).await?;
    admin::bootstrap(&db).await.map_err(|e| e.1)?;
    let (events, _) = tokio::sync::broadcast::channel::<uuid::Uuid>(256);
    agents::cipher()?;
    agents::recover(&db, &events).await?;
    let app = Router::new()
        .route("/api/agents", post(agents::save))
        .route("/api/channels/{id}/agents", get(agents::list).post(agents::add))
        .route("/api/channels/{id}/messages/{message}/cancel", post(agents::cancel))
        .route("/api/channels", get(chat::channels).post(chat::create_channel))
        .route("/api/channels/{id}/members", post(chat::add_member))
        .route("/api/channels/{id}/messages", get(chat::history).post(chat::send))
        .route("/api/channels/{id}/messages/{message}", axum::routing::put(chat::edit).delete(chat::remove))
        .route("/api/ws", get(chat::socket))
        .route("/api/login", post(auth::login))
        .route("/api/logout", post(auth::logout))
        .route("/api/me", get(auth::me))
        .route("/api/password", post(auth::change_password))
        .route("/api/admin/users", get(admin::list_users).post(admin::create_user))
        .route("/api/admin/users/{id}/reset", post(admin::reset_password))
        .route("/api/admin/users/{id}/deactivate", post(admin::deactivate))
        .layer(axum::Extension(events))
        .with_state(db);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    axum::serve(listener, app).await?;
    Ok(())
}
