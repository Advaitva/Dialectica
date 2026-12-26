# Build status

## Now
Phase 1 is partial. Backend first version ran and login returned 200 (reported by owner). The user-list endpoint and web app added since need a fresh build. Web: http://localhost:3000
Written: schema migration, login/logout/me, password change, admin create/reset/deactivate, audit log, Compose.
Missing from Phase 1: Flutter app, profile editing, avatars, integration tests, README.

## Run
    cp .env.example .env   # edit the passwords
    docker compose up --build
    cargo test --manifest-path backend/Cargo.toml   # needs Rust
    curl -c jar -H 'content-type: application/json' -d '{"username":"admin","password":"..."}' localhost:8080/api/login
COOKIE_SECURE=false is for local HTTP only. Change the admin password via POST /api/password before using admin routes.

## Plan
1 Foundation. 2 Channels, messages, WebSocket. 3 Providers, agents. 4 Scribe, memory. 5 Mobile completion. 6 Hardening.
Modules to come: channels, messages, realtime, providers, agents, memory, jobs.

## Later schema
channels, memberships, messages (per-channel sequence, client id for de-duplication), message_revisions,
agents, providers, invocations, jobs, memory_records, memory_versions (append-only), memory_proposals,
memory_sources (record to message revision), memory_links, devices.

## Decisions
- Opaque revocable sessions, stored hashed; cookie for web, bearer token for mobile.
- Forced password change currently gates admin routes only; gate chat routes too when added.

## Risks
- Memory drift: track the root source of each claim so AI repetition never counts as corroboration.
- Scribe lag: dossiers must include raw messages newer than Scribe's last processed sequence.
- Concurrency: version-check every memory update; agents only submit proposals.
- Security: chat text is untrusted input to models; agents get no direct write tools.
- Login lockout lets someone lock a known username; add per-IP limits at the reverse proxy.

## Phase 2, part 1 
Channels, membership, messages, live updates. The socket only signals which channel changed; clients fetch after their last sequence number.
Remaining: replies, edit/delete, Markdown, member removal, automated tests.

## Phase 2, part 2 
Replies, editing (earlier versions kept), soft delete (text retained in the database), Markdown.
Scribe must later treat deleted messages as withdrawn and cite the revision it read.
Remaining: member removal, syntax highlighting, automated tests.

## Phase 3 
Needs MASTER_KEY in .env. Agents (Anthropic/OpenAI-compatible), encrypted keys, per-channel availability, @mention, streaming, stop.
Context is the last 40 messages; shared memory is Phase 4.
Remaining: regenerate, @ autocomplete while typing, avatars, disable/remove agent, reasoning settings, tool permissions, mocked-provider tests.
