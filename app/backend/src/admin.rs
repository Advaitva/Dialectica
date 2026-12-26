use crate::{auth::{hash, random_token, User}, Error, Result};
use axum::{extract::{Path, State}, http::StatusCode, Json};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

fn require_admin(u: &User) -> Result<()> {
    if u.is_admin && !u.must_change { Ok(()) } else { Err(Error(StatusCode::FORBIDDEN, "forbidden")) }
}

async fn audit(tx: &mut Transaction<'_, Postgres>, actor: Uuid, action: &str, target: Uuid) -> Result<()> {
    sqlx::query("INSERT INTO audit_events (actor_id, action, target_id) VALUES ($1, $2, $3)")
        .bind(actor).bind(action).bind(target).execute(&mut **tx).await?;
    Ok(())
}

pub async fn bootstrap(db: &PgPool) -> Result<()> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users").fetch_one(db).await?;
    if count > 0 { return Ok(()); }
    let (Ok(name), Ok(pw)) = (std::env::var("ADMIN_USERNAME"), std::env::var("ADMIN_PASSWORD")) else {
        return Err(Error(StatusCode::INTERNAL_SERVER_ERROR, "set ADMIN_USERNAME and ADMIN_PASSWORD"));
    };
    sqlx::query("INSERT INTO users (username, display_name, password_hash, is_admin) VALUES (lower($1), $1, $2, true)")
        .bind(name).bind(hash(pw).await?).execute(db).await?;
    Ok(())
}

pub async fn list_users(user: User, State(db): State<PgPool>) -> Result<Json<serde_json::Value>> {
    require_admin(&user)?;
    let list: serde_json::Value = sqlx::query_scalar("SELECT coalesce(json_agg(json_build_object('id', id, 'username', username,
        'display_name', display_name, 'active', active) ORDER BY username), '[]') FROM users").fetch_one(&db).await?;
    Ok(Json(list))
}

#[derive(Deserialize)]
pub struct NewUser { username: String, display_name: String }

pub async fn create_user(user: User, State(db): State<PgPool>, Json(n): Json<NewUser>) -> Result<Json<serde_json::Value>> {
    require_admin(&user)?;
    let temp = random_token()[..20].to_string();
    let h = hash(temp.clone()).await?;
    let mut tx = db.begin().await?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO users (username, display_name, password_hash) VALUES (lower($1), $2, $3) RETURNING id")
        .bind(n.username).bind(n.display_name).bind(h).fetch_one(&mut *tx).await?;
    audit(&mut tx, user.id, "user.create", id).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "id": id, "temporary_password": temp })))
}

pub async fn reset_password(user: User, State(db): State<PgPool>, Path(id): Path<Uuid>) -> Result<Json<serde_json::Value>> {
    require_admin(&user)?;
    let temp = random_token()[..20].to_string();
    let h = hash(temp.clone()).await?;
    let mut tx = db.begin().await?;
    let done = sqlx::query("UPDATE users SET password_hash = $1, must_change_password = true, failed_logins = 0, locked_until = NULL WHERE id = $2")
        .bind(h).bind(id).execute(&mut *tx).await?;
    if done.rows_affected() == 0 { return Err(Error(StatusCode::NOT_FOUND, "no such user")); }
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, user.id, "user.reset", id).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "temporary_password": temp })))
}

pub async fn deactivate(user: User, State(db): State<PgPool>, Path(id): Path<Uuid>) -> Result<StatusCode> {
    require_admin(&user)?;
    if id == user.id { return Err(Error(StatusCode::BAD_REQUEST, "cannot deactivate yourself")); }
    let mut tx = db.begin().await?;
    let done = sqlx::query("UPDATE users SET active = false WHERE id = $1").bind(id).execute(&mut *tx).await?;
    if done.rows_affected() == 0 { return Err(Error(StatusCode::NOT_FOUND, "no such user")); }
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, user.id, "user.deactivate", id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
