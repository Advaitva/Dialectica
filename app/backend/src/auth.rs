use crate::{Error, Result};
use argon2::{password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString}, Argon2};
use axum::{extract::{FromRequestParts, State}, http::{header, request::Parts, StatusCode}, response::IntoResponse, Json};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use uuid::Uuid;

const DENIED: Error = Error(StatusCode::UNAUTHORIZED, "invalid credentials or session");

pub async fn hash(password: String) -> Result<String> {
    if password.len() < 12 || password.len() > 128 {
        return Err(Error(StatusCode::BAD_REQUEST, "password must be 12-128 bytes"));
    }
    tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng)).map(|h| h.to_string())
    })
    .await.ok().and_then(|r| r.ok())
    .ok_or(Error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"))
}

async fn verify(password: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
    })
    .await.unwrap_or(false)
}

pub fn random_token() -> String {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}
fn digest(token: &str) -> Vec<u8> { Sha256::digest(token.as_bytes()).to_vec() }

pub struct User { pub id: Uuid, pub is_admin: bool, pub must_change: bool, session: Vec<u8> }

impl User {
    pub async fn still_valid(&self, db: &PgPool) -> bool {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM sessions s JOIN users u ON u.id = s.user_id
                            WHERE s.token_hash = $1 AND s.expires_at > now() AND u.active)")
            .bind(&self.session).fetch_one(db).await.unwrap_or(false)
    }
}

impl FromRequestParts<PgPool> for User {
    type Rejection = Error;
    async fn from_request_parts(p: &mut Parts, db: &PgPool) -> Result<Self> {
        let get = |n| p.headers.get(n).and_then(|v| v.to_str().ok());
        let token = get(header::AUTHORIZATION).and_then(|v| v.strip_prefix("Bearer "))
            .or_else(|| get(header::COOKIE)?.split("; ").find_map(|c| c.strip_prefix("session=")))
            .ok_or(DENIED)?;
        let session = digest(token);
        let r = sqlx::query("SELECT u.id, u.is_admin, u.must_change_password FROM sessions s JOIN users u ON u.id = s.user_id
                             WHERE s.token_hash = $1 AND s.expires_at > now() AND u.active")
            .bind(&session).fetch_optional(db).await?.ok_or(DENIED)?;
        Ok(User { id: r.get(0), is_admin: r.get(1), must_change: r.get(2), session })
    }
}

#[derive(Deserialize)]
pub struct Login { username: String, password: String, #[serde(default)] mobile: bool }

pub async fn login(State(db): State<PgPool>, Json(l): Json<Login>) -> Result<impl IntoResponse> {
    // Count the attempt before verifying, so parallel guesses cannot slip past the lock.
    let row = sqlx::query("UPDATE users SET
            failed_logins = CASE WHEN failed_logins >= 4 THEN 0 ELSE failed_logins + 1 END,
            locked_until = CASE WHEN failed_logins >= 4 THEN now() + interval '15 minutes' ELSE NULL END
          WHERE username = lower($1) AND active AND (locked_until IS NULL OR locked_until <= now())
          RETURNING id, password_hash")
        .bind(&l.username).fetch_optional(&db).await?;
    let Some(row) = row else {
        let _ = hash("timing-equaliser".into()).await; // similar cost for unknown users
        return Err(DENIED);
    };
    let id: Uuid = row.get(0);
    if !verify(l.password, row.get(1)).await { return Err(DENIED); }
    sqlx::query("UPDATE users SET failed_logins = 0, locked_until = NULL WHERE id = $1").bind(id).execute(&db).await?;
    let token = random_token();
    sqlx::query("INSERT INTO sessions VALUES ($1, $2, now() + interval '30 days')")
        .bind(digest(&token)).bind(id).execute(&db).await?;
    let secure = if std::env::var("COOKIE_SECURE").as_deref() == Ok("false") { "" } else { "; Secure" };
    let cookie = format!("session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000{secure}");
    // Web clients get only the HttpOnly cookie; mobile stores the token in secure storage.
    let body = if l.mobile { serde_json::json!({ "token": token }) } else { serde_json::json!({}) };
    Ok(([(header::SET_COOKIE, cookie)], Json(body)))
}

pub async fn logout(user: User, State(db): State<PgPool>) -> Result<StatusCode> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1").bind(user.session).execute(&db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(user: User) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "id": user.id, "is_admin": user.is_admin, "must_change_password": user.must_change }))
}

#[derive(Deserialize)]
pub struct Change { current: String, new: String }

pub async fn change_password(user: User, State(db): State<PgPool>, Json(c): Json<Change>) -> Result<StatusCode> {
    let old: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1").bind(user.id).fetch_one(&db).await?;
    if c.new == c.current { return Err(Error(StatusCode::BAD_REQUEST, "choose a different password")); }
    if !verify(c.current, old).await { return Err(DENIED); }
    let new = hash(c.new).await?;
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $1, must_change_password = false WHERE id = $2")
        .bind(new).bind(user.id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2")
        .bind(user.id).bind(user.session).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn password_round_trip() {
        let h = hash("correct horse battery".into()).await.ok().unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify("correct horse battery".into(), h.clone()).await);
        assert!(!verify("wrong password here".into(), h).await);
    }
}
