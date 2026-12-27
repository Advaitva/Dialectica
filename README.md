# Dialectica

Dialectica is a self-hosted chat and AI-agent application. It consists of:

- A Svelte web interface
- A Rust/Axum API
- PostgreSQL with pgvector support
- WebSocket-based live updates
- Agent integrations with encrypted API keys

> **Status:** This project is in active development. Core authentication, channels, messaging, edits, replies, live updates, and agent configuration are implemented. The Flutter app is not implemented yet.

## Requirements

- Docker Desktop (Windows/macOS) or Docker Engine plus Docker Compose (Linux)
- A terminal
- Optional for native backend development: Rust and Cargo

No Node.js or Rust installation is required when using Docker.

## Quick start

All Docker commands in this README run from `app/`:

```bash
cd app
```

### 1. Create the environment file

PowerShell:

```powershell
Copy-Item .env.example .env
```

macOS/Linux:

```bash
cp .env.example .env
```

### 2. Configure `.env`

Open `app/.env` and set:

```dotenv
DB_PASSWORD=replace-with-a-random-database-password
ADMIN_USERNAME=admin
ADMIN_PASSWORD=replace-with-a-password-of-at-least-12-characters
COOKIE_SECURE=false
MASTER_KEY=replace-with-a-64-character-hex-value
```

Generate a strong database password and master key:

PowerShell:

```powershell
openssl rand -hex 32
```

macOS/Linux:

```bash
openssl rand -hex 32
```

Run that command once for `DB_PASSWORD` and once for `MASTER_KEY`. `MASTER_KEY` must be a 64-character hexadecimal value because it protects stored provider API keys.

Keep `COOKIE_SECURE=false` for local HTTP use. Change it to `true` when the app is served over HTTPS.

### 3. Start the application

```bash
docker compose up --build
```

The first build may take several minutes. Docker starts:

- PostgreSQL on the internal Docker network
- The Rust backend on `http://localhost:8080`
- The web interface on `http://localhost:3000`

Open:

- Web app: <http://localhost:3000>
- Backend API: <http://localhost:8080>

Stop the application with `Ctrl+C`. Start it in the background with:

```bash
docker compose up --build -d
```

Stop and remove containers with:

```bash
docker compose down
```

This does not delete the PostgreSQL volume. To delete all application data, including the database, use:

```bash
docker compose down -v
```

## Initial login

The admin account is created automatically if the database has no users yet.

Log in in the web interface using:

- Username: the `ADMIN_USERNAME` value
- Password: the `ADMIN_PASSWORD` value

On first login, enter that same password in **Current password** and choose a different password of at least 12 characters in **New password**. After that, use your new password to log in. Editing `ADMIN_PASSWORD` in `app/.env` does not change the password of an existing account.

You can also log in through the API:

```bash
curl -i -c jar -H "content-type: application/json" \
  -d '{"username":"admin","password":"your-admin-password"}' \
  http://localhost:8080/api/login
```

A successful login returns HTTP 200. A `401` response means the username or password is incorrect.

The API sets an HTTP-only session cookie. For API-only/mobile use, send `"mobile":true` and store the returned bearer token securely:

```bash
curl -i -H "content-type: application/json" \
  -d '{"username":"admin","password":"your-admin-password","mobile":true}' \
  http://localhost:8080/api/login
```

## Common commands

Check container status:

```bash
docker compose ps
```

Follow backend logs:

```bash
docker compose logs -f backend
```

Follow database logs:

```bash
docker compose logs -f db
```

Restart just the backend:

```bash
docker compose up --build -d backend
```

Open a PostgreSQL shell:

```bash
docker compose exec db psql -U postgres -d postgres
```

## Native development

### Backend tests

Rust must be installed locally.

From `app/`:

```bash
cargo test --manifest-path backend/Cargo.toml
```

The Docker build is the easiest way to run the complete application.

### Web development

From `app/web/`:

```bash
npm install
npm run dev
```

Vite's development server and Docker Compose use different access paths, so Docker Compose is preferred for a complete setup.

Run web checks:

```bash
npm run check
npm run build
```

## Database password troubleshooting

PostgreSQL initializes the database password only when its data volume is first created. Changing `DB_PASSWORD` in `.env` later does not automatically change the password stored in the existing PostgreSQL volume.

If the backend reports `28P01` or “password authentication failed,” verify that `.env` and the running containers are consistent:

```bash
docker compose ps
docker compose up -d db
```

With the database running, synchronize the existing `postgres` role password with `DB_PASSWORD`:

```bash
DB_PASSWORD_VALUE=$(grep '^DB_PASSWORD=' .env | cut -d= -f2-)
docker compose exec db psql -U postgres -d postgres -c "ALTER ROLE postgres WITH PASSWORD '$DB_PASSWORD_VALUE';"
docker compose up -d --force-recreate backend
```

Do not put spaces or shell metacharacters in `DB_PASSWORD`; the example and Compose configuration assume a URL-safe value, such as hexadecimal output.

As an alternative, discard the old local database and start fresh:

```bash
docker compose down -v
docker compose up --build
```

This permanently deletes all local users, channels, messages, agents, and sessions.

## API overview

The backend provides these primary route groups:

- Authentication: `/api/login`, `/api/logout`, `/api/me`, `/api/password`
- Channels and messages: `/api/channels`, `/api/channels/{id}/messages`
- Live updates: `/api/ws`
- Agents: `/api/agents`, `/api/channels/{id}/agents`
- Administration: `/api/admin/users`

Session cookies are used by the web app. Mobile clients can use a bearer token in the `Authorization: Bearer <token>` header.

## Project structure

```text
app/
├── backend/          Rust/Axum API
├── migrations/       PostgreSQL SQL migrations
├── web/              Svelte web application
├── Dockerfile        Backend container build
├── docker-compose.yml Container orchestration
├── .env.example      Environment template
└── BUILD_STATUS.md   Development status and roadmap
```

## Security notes

- Never commit `app/.env` or real credentials.
- The repository `.gitignore` excludes `app/.env`.
- Use a private Docker/network deployment and HTTPS in production.
- Keep `MASTER_KEY` stable and secret. Changing or losing it prevents decryption of stored provider API keys.
- Initial admin passwords and temporary user passwords should be changed immediately.
- The login limiter is not a substitute for reverse-proxy-level IP protection.

## Development status

See [`app/BUILD_STATUS.md`](app/BUILD_STATUS.md) for completed phases, remaining work, and project decisions.
