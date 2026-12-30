# AGENTS.md

## Architecture

- Single Rust 2024 crate, `playlist-thing-api`: Poem/`poem-openapi` on Tokio, PostgreSQL via SQLx, and OIDC/JWT authentication. `src/main.rs` wires configuration, the DB pool, migrations, auth, routes, and middleware; `src/lib.rs` exposes the library modules.
- Playlist handlers and their SQL live in `src/api/playlist.rs`; wire types, validation, timestamps, and fingerprinting live in `src/schema/`; OIDC discovery, JWT validation, and the JWKS cache live in `src/auth/`.
- Resource access is stored in `*_member` tables (`playlist_member`, `radio_station_member`, `radio_show_member`, `dj_member`) with one role per `(resource, account)`: `owner` > `editor` > `reader`. Owners can modify, delete, and (later) manage members; editors can modify; readers get the full uncensored read view. Role checks for referenced resources require owner/editor on the referenced resource.
- `PUT /playlists/:id` is a transactional full-document upsert, not a patch. It checks path/body ID equality, write access (`owner`/`editor`) on the playlist, and write access on referenced stations before replacing child rows. Preserve these checks when changing it. Creating a playlist inserts the creator as `owner`; updating as an editor must not promote them.
- Show and DJ relations are managed separately via `GET/PUT /playlists/:id/shows` and `/djs`. Each relation set has its own fingerprint (SHA-256 of the sorted UUID strings), optimistic concurrency via `lastSyncFingerprint`, and does not affect the playlist document fingerprint or `last_modified_at`. Playlist reads expose `showIds`/`showIdsFingerprint` and `djIds`/`djIdsFingerprint` as read-only projections.
- Reads use optional auth; writes require bearer auth. Members (`owner`/`editor`/`reader`) receive the full uncensored `PlaylistRead`; public non-member/anonymous responses censor `internalNotes` and song `attributes`. Private or non-member playlist detail returns 404 rather than exposing existence; readers/editors attempting write or delete operations also get 404. Member management endpoints do not exist yet; see `TODO_ROLES.md`.
- `PlaylistItem` is a `tag`-discriminated union stored as JSONB in the item/queue tables. Item IDs are client-generated, stable across reordering, and unique across `items` plus `queue`. Keep `src/schema/fingerprint.rs` (both the document and relation fingerprint algorithms) synchronized with the web client when changing the schema.

## Setup and running

- `cargo run` loads `.env` with `dotenvy` and requires reachable PostgreSQL and OIDC discovery/JWKS endpoints at startup. Required variables are `DATABASE_URL`, `OAUTH2_METADATA_URL`, and `OAUTH2_AUDIENCES` (comma-separated and non-empty); see `.env.example`. `.env` is gitignored.
- Optional variables: `BIND_ADDR` is the listen address (default `0.0.0.0:3000`); `SERVER_ADDR` is the OpenAPI server URL (default `http://localhost:3000/api/`); `CORS_ALLOWED_ORIGINS` accepts `*` or a comma-separated list; `RUST_LOG` controls logging (default `info`).
- Startup automatically applies the embedded `sqlx::migrate!()` migrations from `migrations/`; there is no separate migration step in the run or CI commands. Add a new timestamped `.up.sql`/`.down.sql` pair for schema changes.
- Request bodies are capped at 1 MiB by `BodySizeLimit`; playlist collection and string limits are in `src/schema/limits.rs`. The API is mounted under `/api`, Swagger UI is at `/swagger`, the OpenAPI spec is at `/openapi.json`, and `GET /api/health` checks database connectivity.

## Verification

Run the same sequence as `.github/workflows/ci.yml` (CI triggers on pushes and PRs to `trunk`):

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features
cargo test --all-targets --all-features
cargo build --release
```

- Run one test with, for example: `cargo test --all-targets --all-features schema::slug::tests::valid_slugs`.
- The current tests are unit tests and need no Postgres or OIDC services. There is no handler/DB integration-test harness or Postgres service in CI yet.
- SQL uses runtime `sqlx::query*` macros, not compile-time checked query macros; `cargo check`/`cargo test` therefore do not validate SQL against a database.
- There is no `rust-toolchain.toml` or custom rustfmt/Clippy configuration; CI uses the stable toolchain and defaults.
