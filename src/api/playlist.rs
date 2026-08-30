use crate::api::responses::{ErrorMessage, StatusMessage};
use crate::api::{ApiAuthorization, ApiData, ApiOptionalAuthorization, ApiTags};
use poem::Result;
use poem::error::InternalServerError;
use poem::web::Data;
use poem_openapi::{
    ApiResponse, Object, OpenApi, Union,
    param::{Path, Query},
    payload::Json,
};
use sqlx::types::chrono::{DateTime, Utc};
use std::collections::HashMap;
use uuid::Uuid;

const MAX_PLAYLISTS_PER_PAGE: i64 = 100;

#[derive(Object, serde::Deserialize, serde::Serialize)]
#[oai(rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
struct BasePlaylistItem {
    seconds: u32,
    internal_notes: String,
    public_notes: String,
}

#[derive(Object, serde::Deserialize, serde::Serialize)]
struct SongMetadata {
    artist: String,
    title: String,
    album: String,
    released: String,
    label: String,

    attributes: HashMap<String, String>,
}

#[derive(Object, serde::Deserialize, serde::Serialize)]
struct Song {
    #[oai(flatten)]
    #[serde(flatten)]
    base: BasePlaylistItem,

    content: SongMetadata,
}

#[derive(Object, serde::Deserialize, serde::Serialize)]
struct AirBreak {
    #[oai(flatten)]
    #[serde(flatten)]
    base: BasePlaylistItem,
}

#[derive(Object, serde::Deserialize, serde::Serialize)]
struct AirBreakWithBackgroundMusic {
    #[oai(flatten)]
    #[serde(flatten)]
    base: BasePlaylistItem,

    content: SongMetadata,
}

#[derive(Union, serde::Deserialize, serde::Serialize)]
#[oai(discriminator_name = "tag")]
#[serde(tag = "tag")]
enum PlaylistItem {
    Song(Song),
    AirBreak(AirBreak),
    AirBreakWithBackgroundMusic(AirBreakWithBackgroundMusic),
}

#[derive(Object, sqlx::FromRow)]
struct Broadcast {
    start: DateTime<Utc>,
    duration: i64,
}

/// Playlist data returned and ingested by /playlists/:id API endpoint when authenticated
#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct Playlist {
    id: Uuid,

    name: String,
    slug: Option<String>,
    description: String,
    public: bool,
    broadcasts: Vec<Broadcast>,
    created_at: DateTime<Utc>,
    last_modified_at: DateTime<Utc>,

    items: Vec<PlaylistItem>,
    queue: Vec<PlaylistItem>,

    show_ids: Vec<Uuid>,

    dj_ids: Vec<Uuid>,
}

/// Playlist data returned by /playlists/:id API endpoint when not authenticated
#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct PublicPlaylist {
    id: Uuid,

    name: String,
    slug: Option<String>,
    description: String,
    broadcasts: Vec<Broadcast>,

    items: Vec<PlaylistItem>,

    show_ids: Vec<Uuid>,

    dj_ids: Vec<Uuid>,
}

#[derive(Union)]
enum MaybePublicPlaylist {
    Playlist(Playlist),
    PublicPlaylist(PublicPlaylist),
}

/// Summarized playlist data returned by /playlists API endpoint when authenticated
#[derive(Object, sqlx::FromRow)]
#[oai(rename_all = "camelCase")]
struct PlaylistSummary {
    id: Uuid,

    name: String,
    slug: Option<String>,
    public: bool,
    created_at: DateTime<Utc>,
    last_modified_at: DateTime<Utc>,

    broadcast_count: i64,
    show_count: i64,
    first_broadcast_start: Option<DateTime<Utc>>,
}

/// Summarized playlist data returned by /playlists API endpoint when not authenticated
#[derive(Object, sqlx::FromRow)]
#[oai(rename_all = "camelCase")]
struct PublicPlaylistSummary {
    id: Uuid,

    name: String,
    slug: Option<String>,

    broadcast_count: i64,
    show_count: i64,
    first_broadcast_start: Option<DateTime<Utc>>,
}

#[derive(Union)]
enum MaybePublicPlaylistSummary {
    PlaylistSummary(PlaylistSummary),
    PublicPlaylistSummary(PublicPlaylistSummary),
}

#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct PaginatedPlaylists {
    total: i64,
    limit: i64,
    offset: i64,
    items: Vec<MaybePublicPlaylistSummary>,
}

fn build_link_header(limit: i64, offset: i64, total: i64, owner: Option<Uuid>) -> String {
    let base = "/playlists";
    let owner_query = owner
        .map(|o| format!("&owner={o}"))
        .unwrap_or_default();
    let mut links = Vec::new();
    links.push(format!(
        "<{base}?limit={limit}&offset=0{owner_query}>; rel=\"first\""
    ));
    let last_offset = if total > 0 {
        ((total - 1) / limit) * limit
    } else {
        0
    };
    links.push(format!(
        "<{base}?limit={limit}&offset={last_offset}{owner_query}>; rel=\"last\""
    ));
    if offset > 0 {
        let prev = (offset - limit).max(0);
        links.push(format!(
            "<{base}?limit={limit}&offset={prev}{owner_query}>; rel=\"prev\""
        ));
    }
    if offset + limit < total {
        let next = offset + limit;
        links.push(format!(
            "<{base}?limit={limit}&offset={next}{owner_query}>; rel=\"next\""
        ));
    }
    links.join(", ")
}

#[derive(ApiResponse)]
enum ListResponse {
    #[oai(status = 200)]
    Playlists(
        Json<PaginatedPlaylists>,
        #[oai(header = "X-Total-Count")] i64,
        #[oai(header = "Link")] String,
    ),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 403)]
    Forbidden(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum GetResponse {
    #[oai(status = 200)]
    Playlist(Json<MaybePublicPlaylist>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum UpdateResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 403)]
    Forbidden(Json<ErrorMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum DeleteResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),
}

pub struct PlaylistApi;

#[OpenApi(tag = "ApiTags::Playlists")]
impl PlaylistApi {
    #[oai(path = "/playlists", method = "get")]
    async fn list(
        &self,
        Data(data): Data<&ApiData>,
        Query(limit): Query<Option<i64>>,
        Query(offset): Query<Option<i64>>,
        Query(owner): Query<Option<Uuid>>,
        auth: ApiOptionalAuthorization,
    ) -> Result<ListResponse> {
        let account_id = match auth {
            ApiOptionalAuthorization::ApiAuthorization(ApiAuthorization(bearer)) => {
                let Ok(claims) = data.auth_state.authorize(bearer).await else {
                    return Ok(ListResponse::Unauthorized(Json(ErrorMessage {
                        error: "not authorized".to_string(),
                    })));
                };
                let Some(account_id) = claims.sub else {
                    return Ok(ListResponse::Unauthorized(Json(ErrorMessage {
                        error: "not authorized".to_string(),
                    })));
                };

                Some(account_id)
            }
            ApiOptionalAuthorization::NoAuth => None,
        };

        let pg_pool = &data.pg_pool;

        let limit = limit.unwrap_or(20).clamp(1, MAX_PLAYLISTS_PER_PAGE);
        let offset = offset.unwrap_or(0).max(0);

        if let Some(owner) = owner {
            let authorized = if let Some(account_id) = account_id {
                owner.to_string() == account_id
            } else {
                false
            };

            if !authorized {
                return Ok(ListResponse::Forbidden(Json(ErrorMessage {
                    error: "not authorized".to_string(),
                })));
            }

            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)
                 FROM playlist
                 JOIN playlist_owner ON playlist_owner.playlist_id = playlist.id
                 WHERE playlist_owner.account_id = $1::uuid",
            )
            .bind(owner)
            .fetch_one(pg_pool)
            .await
            .map_err(InternalServerError)?;

            let items: Vec<MaybePublicPlaylistSummary> = sqlx::query_as(
                "SELECT
                    playlist.id, playlist.name, playlist.slug,
                    playlist.public, playlist.created_at,
                    playlist.last_modified_at,
                    (SELECT COUNT(*) FROM playlist_broadcast WHERE playlist_broadcast.playlist_id = playlist.id) AS broadcast_count,
                    (SELECT COUNT(*) FROM playlist_show WHERE playlist_show.playlist_id = playlist.id) AS show_count,
                    (SELECT MIN(playlist_broadcast.start) FROM playlist_broadcast WHERE playlist_broadcast.playlist_id = playlist.id) AS first_broadcast_start
                FROM playlist
                JOIN playlist_owner ON playlist_owner.playlist_id = playlist.id
                WHERE playlist_owner.account_id = $1::uuid
                ORDER BY playlist.last_modified_at DESC, playlist.id DESC
                LIMIT $2 OFFSET $3",
            )
            .bind(owner)
            .bind(limit)
            .bind(offset)
            .fetch_all(pg_pool)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(MaybePublicPlaylistSummary::PlaylistSummary)
            .collect();

            let link = build_link_header(limit, offset, total, Some(owner));
            let paginated = PaginatedPlaylists {
                total,
                limit,
                offset,
                items,
            };
            Ok(ListResponse::Playlists(Json(paginated), total, link))
        } else {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM playlist WHERE playlist.public = TRUE",
            )
            .fetch_one(pg_pool)
            .await
            .map_err(InternalServerError)?;

            let items: Vec<MaybePublicPlaylistSummary> = sqlx::query_as(
                "SELECT
                    playlist.id, playlist.name, playlist.slug,
                    (SELECT COUNT(*) FROM playlist_broadcast WHERE playlist_broadcast.playlist_id = playlist.id) AS broadcast_count,
                    (SELECT COUNT(*) FROM playlist_show WHERE playlist_show.playlist_id = playlist.id) AS show_count,
                    (SELECT MIN(playlist_broadcast.start) FROM playlist_broadcast WHERE playlist_broadcast.playlist_id = playlist.id) AS first_broadcast_start
                FROM playlist
                WHERE playlist.public = TRUE
                ORDER BY first_broadcast_start DESC NULLS LAST, playlist.id DESC
                LIMIT $1 OFFSET $2",
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pg_pool)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(MaybePublicPlaylistSummary::PublicPlaylistSummary)
            .collect();

            let link = build_link_header(limit, offset, total, None);
            let paginated = PaginatedPlaylists {
                total,
                limit,
                offset,
                items,
            };
            Ok(ListResponse::Playlists(Json(paginated), total, link))
        }
    }

    #[oai(path = "/playlists/:id", method = "get")]
    async fn get(
        &self,
        Path(id): Path<Uuid>,
        Data(data): Data<&ApiData>,
        auth: ApiOptionalAuthorization,
    ) -> Result<GetResponse> {
        let account_id = match auth {
            ApiOptionalAuthorization::ApiAuthorization(ApiAuthorization(bearer)) => {
                let Ok(claims) = data.auth_state.authorize(bearer).await else {
                    return Ok(GetResponse::Unauthorized(Json(ErrorMessage {
                        error: "not authorized".to_string(),
                    })));
                };
                let Some(account_id) = claims.sub else {
                    return Ok(GetResponse::Unauthorized(Json(ErrorMessage {
                        error: "not authorized".to_string(),
                    })));
                };

                Some(account_id)
            }
            ApiOptionalAuthorization::NoAuth => None,
        };

        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(InternalServerError)?;

        let authorized = if let Some(account_id) = account_id {
            let authorized: bool = sqlx::query_scalar(
                "SELECT
                    EXISTS (SELECT 1 FROM playlist_owner WHERE playlist_id = $1::uuid AND account_id = $2::uuid)",
            )
            .bind(id)
            .bind(&account_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(InternalServerError)?;

            authorized
        } else {
            false
        };

        if authorized {
            #[derive(sqlx::FromRow)]
            struct PlaylistQueryResult {
                name: String,
                slug: Option<String>,
                description: String,
                public: bool,
                created_at: DateTime<Utc>,
                last_modified_at: DateTime<Utc>,
            }

            let playlist: PlaylistQueryResult = sqlx::query_as(
                "SELECT name, slug, description, public,
                    created_at, last_modified_at
                FROM playlist
                WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(InternalServerError)?;

            let dj_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT dj_id
                    FROM playlist_dj
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let show_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT show_id
                    FROM playlist_show
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let broadcasts: Vec<Broadcast> = sqlx::query_as(
                "SELECT start, duration
                    FROM playlist_broadcast
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?;

            let items: Vec<PlaylistItem> = sqlx::query_as(
                "SELECT content
                    FROM playlist_item
                    WHERE playlist_id = $1
                    ORDER BY playlist_position",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(sqlx::types::Json(x),)| x)
            .collect();

            let queue_items: Vec<PlaylistItem> = sqlx::query_as(
                "SELECT content
                    FROM playlist_queue_item
                    WHERE playlist_id = $1
                    ORDER BY playlist_position",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(sqlx::types::Json(x),)| x)
            .collect();

            tx.commit().await.map_err(InternalServerError)?;

            let playlist = Playlist {
                id,
                name: playlist.name,
                slug: playlist.slug,
                description: playlist.description,
                public: playlist.public,
                broadcasts,
                created_at: playlist.created_at,
                last_modified_at: playlist.last_modified_at,
                items,
                queue: queue_items,
                show_ids,
                dj_ids,
            };
            let result = MaybePublicPlaylist::Playlist(playlist);
            Ok(GetResponse::Playlist(Json(result)))
        } else {
            #[derive(sqlx::FromRow)]
            struct PlaylistQueryResult {
                name: String,
                slug: Option<String>,
                description: String,
            }

            let playlist: Option<PlaylistQueryResult> = sqlx::query_as(
                "SELECT name, slug, description
                FROM playlist
                WHERE id = $1 AND public = TRUE",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(InternalServerError)?;

            let Some(playlist) = playlist else {
                return Ok(GetResponse::NotFound(Json(ErrorMessage {
                    error: "playlist not found".to_string(),
                })));
            };

            let dj_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT dj_id
                    FROM playlist_dj
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let show_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT show_id
                    FROM playlist_show
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let broadcasts: Vec<Broadcast> = sqlx::query_as(
                "SELECT start, duration
                    FROM playlist_broadcast
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?;

            let items: Vec<PlaylistItem> = sqlx::query_as(
                "SELECT content
                    FROM playlist_item
                    WHERE playlist_id = $1
                    ORDER BY playlist_position",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(InternalServerError)?
            .into_iter()
            .map(|(sqlx::types::Json(x),)| x)
            .collect();

            tx.commit().await.map_err(InternalServerError)?;

            let public_playlist = PublicPlaylist {
                id,
                name: playlist.name,
                slug: playlist.slug,
                description: playlist.description,
                broadcasts,
                items,
                show_ids,
                dj_ids,
            };
            let result = MaybePublicPlaylist::PublicPlaylist(public_playlist);
            Ok(GetResponse::Playlist(Json(result)))
        }
    }

    #[oai(path = "/playlists/:id", method = "put")]
    async fn update(
        &self,
        id: Path<Uuid>,
        playlist: Json<Playlist>,
        Data(data): Data<&ApiData>,
        ApiAuthorization(bearer): ApiAuthorization,
    ) -> Result<UpdateResponse> {
        if id.0 != playlist.id {
            return Ok(UpdateResponse::Error(Json(ErrorMessage {
                error: "request path id does not match request body id".to_string(),
            })));
        }

        let Ok(claims) = data.auth_state.authorize(bearer).await else {
            return Ok(UpdateResponse::Unauthorized(Json(ErrorMessage {
                error: "not authorized".to_string(),
            })));
        };
        let Some(account_id) = claims.sub else {
            return Ok(UpdateResponse::Unauthorized(Json(ErrorMessage {
                error: "not authorized".to_string(),
            })));
        };

        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(InternalServerError)?;

        let authorized: bool = sqlx::query_scalar(
            "SELECT
                NOT EXISTS (SELECT 1 FROM playlist WHERE id = $1::uuid)
                OR EXISTS (SELECT 1 FROM playlist_owner WHERE playlist_id = $1::uuid AND account_id = $2::uuid)",
        )
        .bind(playlist.id)
        .bind(&account_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(InternalServerError)?;

        if !authorized {
            return Ok(UpdateResponse::Forbidden(Json(ErrorMessage {
                error: "not authorized".to_string(),
            })));
        }

        let owner_account_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT account_id FROM playlist_owner WHERE playlist_id = $1::uuid",
        )
        .bind(playlist.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(InternalServerError)?;

        sqlx::query("DELETE FROM playlist WHERE id = $1::uuid")
            .bind(playlist.id)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;

        sqlx::query(
            "INSERT INTO playlist (id, name, slug, description, public, created_at, last_modified_at)
             VALUES ($1::uuid, $2, $3, $4, $5, $6, $7)",
        )
        .bind(playlist.id)
        .bind(&playlist.name)
        .bind(&playlist.slug)
        .bind(&playlist.description)
        .bind(playlist.public)
        .bind(playlist.created_at)
        .bind(playlist.last_modified_at)
        .execute(&mut *tx)
        .await
        .map_err(InternalServerError)?;

        sqlx::query("INSERT INTO account (id) VALUES ($1::uuid) ON CONFLICT (id) DO NOTHING")
            .bind(&account_id)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;

        for owner_id in owner_account_ids {
            sqlx::query(
                "INSERT INTO playlist_owner (playlist_id, account_id) VALUES ($1::uuid, $2::uuid)",
            )
            .bind(playlist.id)
            .bind(owner_id)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;
        }

        sqlx::query(
            "INSERT INTO playlist_owner (playlist_id, account_id) VALUES ($1::uuid, $2::uuid) ON CONFLICT DO NOTHING",
        )
        .bind(playlist.id)
        .bind(&account_id)
        .execute(&mut *tx)
        .await
        .map_err(InternalServerError)?;

        for broadcast in &playlist.broadcasts {
            sqlx::query(
                "INSERT INTO playlist_broadcast (playlist_id, start, duration) VALUES ($1::uuid, $2, $3)",
            )
            .bind(playlist.id)
            .bind(broadcast.start)
            .bind(broadcast.duration)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;
        }

        for show_id in &playlist.show_ids {
            sqlx::query(
                "INSERT INTO playlist_show (playlist_id, show_id) VALUES ($1::uuid, $2::uuid)",
            )
            .bind(playlist.id)
            .bind(show_id)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;
        }

        for dj_id in &playlist.dj_ids {
            sqlx::query("INSERT INTO playlist_dj (playlist_id, dj_id) VALUES ($1::uuid, $2::uuid)")
                .bind(playlist.id)
                .bind(dj_id)
                .execute(&mut *tx)
                .await
                .map_err(InternalServerError)?;
        }

        for (position, item) in playlist.items.iter().enumerate() {
            sqlx::query(
                "INSERT INTO playlist_item (playlist_id, content, playlist_position) VALUES ($1::uuid, $2, $3)",
            )
            .bind(playlist.id)
            .bind(sqlx::types::Json(item))
            .bind(position as i64)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;
        }

        for (position, item) in playlist.queue.iter().enumerate() {
            sqlx::query(
                "INSERT INTO playlist_queue_item (playlist_id, content, playlist_position) VALUES ($1::uuid, $2, $3)",
            )
            .bind(playlist.id)
            .bind(sqlx::types::Json(item))
            .bind(position as i64)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;
        }

        tx.commit().await.map_err(InternalServerError)?;

        Ok(UpdateResponse::Ok(Json(StatusMessage {
            status: "OK".to_string(),
        })))
    }

    #[oai(path = "/playlists/:id", method = "delete")]
    async fn delete(
        &self,
        Path(playlist_id): Path<Uuid>,
        Data(data): Data<&ApiData>,
        ApiAuthorization(bearer): ApiAuthorization,
    ) -> Result<DeleteResponse> {
        let Ok(claims) = data.auth_state.authorize(bearer).await else {
            return Ok(DeleteResponse::Unauthorized(Json(ErrorMessage {
                error: "not authorized".to_string(),
            })));
        };
        let Some(account_id) = claims.sub else {
            return Ok(DeleteResponse::Unauthorized(Json(ErrorMessage {
                error: "not authorized".to_string(),
            })));
        };

        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(InternalServerError)?;

        let playlist_id: Option<Uuid> = sqlx::query_as(
            "SELECT playlist_id
            FROM playlist_owner
            WHERE playlist_id = $1::uuid AND account_id = $2::uuid",
        )
        .bind(playlist_id)
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(InternalServerError)?
        .map(|(x,)| x);

        let Some(playlist_id) = playlist_id else {
            return Ok(DeleteResponse::NotFound(Json(ErrorMessage {
                error: "playlist not found".to_string(),
            })));
        };

        sqlx::query("DELETE FROM playlist WHERE id = $1")
            .bind(playlist_id)
            .execute(&mut *tx)
            .await
            .map_err(InternalServerError)?;

        tx.commit().await.map_err(InternalServerError)?;

        Ok(DeleteResponse::Ok(Json(StatusMessage {
            status: "OK".to_string(),
        })))
    }
}
