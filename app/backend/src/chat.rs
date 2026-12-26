use crate::{auth::User, Error, Result};
use axum::{extract::{ws::{Message, WebSocket, WebSocketUpgrade}, Path, Query, State}, http::{header, HeaderMap, StatusCode}, response::Response, Extension, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::time::Duration;
use tokio::sync::broadcast::{error::RecvError, Receiver, Sender};
use uuid::Uuid;

pub type Events = Sender<Uuid>;

fn ready(u: &User) -> Result<()> {
    if u.must_change { Err(Error(StatusCode::FORBIDDEN, "change your password first")) } else { Ok(()) }
}
pub async fn member(db: &PgPool, u: &User, channel: Uuid) -> Result<()> {
    ready(u)?;
    let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM channel_members WHERE channel_id = $1 AND user_id = $2)")
        .bind(channel).bind(u.id).fetch_one(db).await?;
    if ok { Ok(()) } else { Err(Error(StatusCode::NOT_FOUND, "no such channel")) }
}
pub fn admin(u: &User) -> Result<()> {
    ready(u)?;
    if u.is_admin { Ok(()) } else { Err(Error(StatusCode::FORBIDDEN, "forbidden")) }
}

pub async fn channels(u: User, State(db): State<PgPool>) -> Result<Json<Value>> {
    ready(&u)?;
    let v: Value = sqlx::query_scalar("SELECT coalesce(json_agg(json_build_object('id', c.id, 'name', c.name,
            'description', c.description) ORDER BY c.name), '[]')
        FROM channels c JOIN channel_members m ON m.channel_id = c.id WHERE m.user_id = $1")
        .bind(u.id).fetch_one(&db).await?;
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct NewChannel { name: String, #[serde(default)] description: String }

pub async fn create_channel(u: User, State(db): State<PgPool>, Extension(ev): Extension<Events>, Json(n): Json<NewChannel>) -> Result<Json<Value>> {
    admin(&u)?;
    if n.name.trim().is_empty() || n.name.len() > 80 { return Err(Error(StatusCode::BAD_REQUEST, "name must be 1-80 bytes")); }
    let mut tx = db.begin().await?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO channels (name, description) VALUES ($1, $2) RETURNING id")
        .bind(n.name.trim()).bind(&n.description).fetch_one(&mut *tx).await?;
    sqlx::query("INSERT INTO channel_members VALUES ($1, $2)").bind(id).bind(u.id).execute(&mut *tx).await?;
    tx.commit().await?;
    let _ = ev.send(id);
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
pub struct NewMember { username: String }

pub async fn add_member(u: User, Path(channel): Path<Uuid>, State(db): State<PgPool>, Extension(ev): Extension<Events>, Json(n): Json<NewMember>) -> Result<StatusCode> {
    member(&db, &u, channel).await?;
    admin(&u)?;
    let done = sqlx::query("INSERT INTO channel_members SELECT $1, id FROM users WHERE username = lower($2) AND active ON CONFLICT DO NOTHING")
        .bind(channel).bind(n.username).execute(&db).await?;
    if done.rows_affected() == 0 { return Err(Error(StatusCode::NOT_FOUND, "no such user, or already a member")); }
    let _ = ev.send(channel);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct After { #[serde(default)] after: i64 }

pub async fn history(u: User, Path(channel): Path<Uuid>, Query(q): Query<After>, State(db): State<PgPool>) -> Result<Json<Value>> {
    member(&db, &u, channel).await?;
    let v: Value = sqlx::query_scalar("SELECT coalesce(json_agg(t ORDER BY t.rev), '[]') FROM
          (SELECT m.seq, m.rev, m.id, m.user_id, m.reply_to, m.created_at AS at, coalesce(x.display_name, g.name) AS author, m.agent_id IS NOT NULL AS agent, m.status,
                  CASE WHEN m.deleted_at IS NULL THEN m.body ELSE '' END AS body,
                  m.deleted_at IS NOT NULL AS deleted, m.edited_at IS NOT NULL AS edited
             FROM messages m LEFT JOIN users x ON x.id = m.user_id LEFT JOIN agents g ON g.id = m.agent_id
            WHERE m.channel_id = $1 AND m.rev > $2 ORDER BY m.rev LIMIT 200) t")
        .bind(channel).bind(q.after).fetch_one(&db).await?;
    Ok(Json(v))
}

fn check_body(body: &str) -> Result<()> {
    if body.trim().is_empty() || body.chars().count() > 8000 { return Err(Error(StatusCode::BAD_REQUEST, "message must be 1-8000 characters")); }
    Ok(())
}

#[derive(Deserialize)]
pub struct Post { client_id: Uuid, body: String, reply_to: Option<Uuid> }

pub async fn send(u: User, Path(channel): Path<Uuid>, State(db): State<PgPool>, Extension(ev): Extension<Events>, Json(p): Json<Post>) -> Result<StatusCode> {
    member(&db, &u, channel).await?;
    check_body(&p.body)?;
    let mut tx = db.begin().await?;
    // The row lock makes revision order match commit order, so catch-up cannot skip a change.
    let rev: i64 = sqlx::query_scalar("UPDATE channels SET last_seq = last_seq + 1 WHERE id = $1 RETURNING last_seq")
        .bind(channel).fetch_one(&mut *tx).await?;
    let sent: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM messages WHERE channel_id = $1 AND user_id = $2 AND client_id = $3)")
        .bind(channel).bind(u.id).bind(p.client_id).fetch_one(&mut *tx).await?;
    if sent { return Ok(StatusCode::OK); }
    if let Some(parent) = p.reply_to {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM messages WHERE id = $1 AND channel_id = $2)")
            .bind(parent).bind(channel).fetch_one(&mut *tx).await?;
        if !ok { return Err(Error(StatusCode::BAD_REQUEST, "reply target is not in this channel")); }
    }
    let id: Uuid = sqlx::query_scalar("INSERT INTO messages (channel_id, seq, rev, user_id, client_id, body, reply_to) VALUES ($1, $2, $2, $3, $4, $5, $6) RETURNING id")
        .bind(channel).bind(rev).bind(u.id).bind(p.client_id).bind(&p.body).bind(p.reply_to).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    let _ = ev.send(channel);
    crate::agents::invoke(db.clone(), ev.clone(), channel, id, u.id, &p.body);
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
pub struct Edit { body: String }

pub async fn edit(u: User, Path((channel, id)): Path<(Uuid, Uuid)>, State(db): State<PgPool>, Extension(ev): Extension<Events>, Json(e): Json<Edit>) -> Result<StatusCode> {
    check_body(&e.body)?;
    change(&db, &u, &ev, channel, id, Some(e.body)).await
}

pub async fn remove(u: User, Path((channel, id)): Path<(Uuid, Uuid)>, State(db): State<PgPool>, Extension(ev): Extension<Events>) -> Result<StatusCode> {
    change(&db, &u, &ev, channel, id, None).await
}

// Some(body) edits (author only); None hides (author or admin). Text is retained either way.
async fn change(db: &PgPool, u: &User, ev: &Events, channel: Uuid, id: Uuid, body: Option<String>) -> Result<StatusCode> {
    member(db, u, channel).await?;
    let mut tx = db.begin().await?;
    let rev: i64 = sqlx::query_scalar("UPDATE channels SET last_seq = last_seq + 1 WHERE id = $1 RETURNING last_seq")
        .bind(channel).fetch_one(&mut *tx).await?;
    let (owner, old, deleted): (Option<Uuid>, String, bool) = sqlx::query_as("SELECT user_id, body, deleted_at IS NOT NULL FROM messages WHERE id = $1 AND channel_id = $2")
        .bind(id).bind(channel).fetch_optional(&mut *tx).await?
        .ok_or(Error(StatusCode::NOT_FOUND, "no such message"))?;
    if owner != Some(u.id) && !(body.is_none() && u.is_admin) { return Err(Error(StatusCode::FORBIDDEN, "forbidden")); }
    if deleted {
        return if body.is_none() { Ok(StatusCode::NO_CONTENT) } else { Err(Error(StatusCode::CONFLICT, "message was deleted")) };
    }
    if let Some(new) = body {
        sqlx::query("INSERT INTO message_revisions (message_id, rev, body) VALUES ($1, $2, $3)")
            .bind(id).bind(rev).bind(old).execute(&mut *tx).await?;
        sqlx::query("UPDATE messages SET body = $1, rev = $2, edited_at = now() WHERE id = $3")
            .bind(new).bind(rev).bind(id).execute(&mut *tx).await?;
    } else {
        sqlx::query("UPDATE messages SET rev = $1, deleted_at = now(), deleted_by = $2 WHERE id = $3")
            .bind(rev).bind(u.id).bind(id).execute(&mut *tx).await?;
        if owner != Some(u.id) {
            sqlx::query("INSERT INTO audit_events (actor_id, action, target_id) VALUES ($1, 'message.delete', $2)")
                .bind(u.id).bind(id).execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    let _ = ev.send(channel);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn socket(u: User, headers: HeaderMap, State(db): State<PgPool>, Extension(ev): Extension<Events>, ws: WebSocketUpgrade) -> Result<Response> {
    ready(&u)?;
    let get = |n| headers.get(n).and_then(|v| v.to_str().ok());
    // Browsers always send Origin; refuse other origins. Native apps send none.
    if let Some(origin) = get(header::ORIGIN) {
        if origin.split_once("://").map(|x| x.1) != get(header::HOST) { return Err(Error(StatusCode::FORBIDDEN, "bad origin")); }
    }
    let rx = ev.subscribe();
    Ok(ws.on_upgrade(move |s| push(s, u, db, rx)))
}

async fn push(mut ws: WebSocket, u: User, db: PgPool, mut rx: Receiver<Uuid>) {
    let mut beat = tokio::time::interval(Duration::from_secs(30));
    loop {
        let out = tokio::select! {
            e = rx.recv() => match e {
                Ok(id) => {
                    if !u.still_valid(&db).await { break; }
                    if member(&db, &u, id).await.is_err() { continue; }
                    Message::Text(id.to_string().into())
                }
                Err(RecvError::Lagged(_)) => Message::Text("sync".into()),
                Err(_) => break,
            },
            _ = beat.tick() => {
                if !u.still_valid(&db).await { break; }
                Message::Ping(Default::default())
            }
            m = ws.recv() => match m { Some(Ok(_)) => continue, _ => break },
        };
        if ws.send(out).await.is_err() { break; }
    }
}
