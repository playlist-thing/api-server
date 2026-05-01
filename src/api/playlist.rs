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
use std::collections::HashMap;
use uuid::Uuid;

const MAX_PLAYLISTS_PER_PAGE: i64 = 100;

#[derive(Object, serde::Deserialize)]
struct BasePlaylistItem {
    id: u64,
    seconds: u32,
    notes: String,
}

#[derive(Object, serde::Deserialize)]
struct SongMetadata {
    artist: String,
    title: String,
    album: String,
    released: String,
    label: String,

    attributes: HashMap<String, String>,
}

#[derive(Object, serde::Deserialize)]
struct Song {
    #[oai(flatten)]
    #[serde(flatten)]
    base: BasePlaylistItem,

    content: SongMetadata,
}

#[derive(Object, serde::Deserialize)]
struct AirBreak {
    #[oai(flatten)]
    #[serde(flatten)]
    base: BasePlaylistItem,
}

#[derive(Object, serde::Deserialize)]
struct AirBreakWithBackgroundMusic {
    #[oai(flatten)]
    #[serde(flatten)]
    base: BasePlaylistItem,

    content: SongMetadata,
}

#[derive(Union, serde::Deserialize)]
#[oai(discriminator_name = "tag")]
#[serde(tag = "tag")]
enum PlaylistItem {
    Song(Song),
    AirBreak(AirBreak),
    AirBreakWithBackgroundMusic(AirBreakWithBackgroundMusic),
}

#[derive(Object, sqlx::FromRow)]
struct Broadcast {
    start: i64,
    duration: i64,
}

/// Playlist data returned by /playlists/:id API endpoint
#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct Playlist {
    id: Uuid,

    name: String,
    slug: String,
    description: String,
    public: bool,
    broadcast: Option<Broadcast>,
    created_at: i64,
    last_modified_at: i64,

    items: Vec<PlaylistItem>,
    queue: Vec<PlaylistItem>,

    show_id: Option<Uuid>,

    dj_ids: Vec<Uuid>,
}

/// Redacted playlist data returned by /playlists API endpoint
#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct PlaylistSummary {
    id: Uuid,

    name: String,
    slug: String,
    public: bool,
    broadcast: Option<Broadcast>,

    show_id: Option<Uuid>,
}

#[derive(ApiResponse)]
enum GetResponse {
    #[oai(status = 200)]
    Playlist(Json<Playlist>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum UpdateResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum DeleteResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),
}

pub struct PlaylistApi;

#[OpenApi(tag = "ApiTags::Playlists")]
impl PlaylistApi {
    #[oai(path = "/playlists", method = "get")]
    async fn get_all(
        &self,
        Data(data): Data<&ApiData>,
        auth: ApiOptionalAuthorization,
        Query(limit): Query<Option<i64>>,
        Query(offset): Query<Option<i64>>,
    ) -> Result<Json<Vec<PlaylistSummary>>> {
        let pg_pool = &data.pg_pool;

        #[derive(sqlx::FromRow)]
        struct PlaylistQueryResult {
            id: Uuid,
            name: String,
            slug: String,
            public: bool,
            broadcast_start: Option<i64>,
            broadcast_duration: Option<i64>,
            show_id: Option<Uuid>,
        }

        let limit = limit.unwrap_or(20).max(MAX_PLAYLISTS_PER_PAGE);
        let offset = offset.unwrap_or(0);

        let playlists: Vec<PlaylistQueryResult> = sqlx::query_as(
            "SELECT
                id, name, slug, public,
                playlist_broadcast.start broadcast_start,
                playlist_broadcast.duration broadcast_duration,
                show_id
            FROM playlist
            LEFT JOIN playlist_broadcast ON playlist.id = playlist_broadcast.playlist_id
            WHERE public = TRUE
            ORDER BY playlist.last_modified_at DESC
            LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(pg_pool)
        .await
        .map_err(InternalServerError)?;

        Ok(Json(
            playlists
                .into_iter()
                .map(|playlist| PlaylistSummary {
                    id: playlist.id,
                    name: playlist.name,
                    slug: playlist.slug,
                    public: playlist.public,
                    broadcast: if let Some(broadcast_start) = playlist.broadcast_start {
                        Some(Broadcast {
                            start: broadcast_start,
                            // Both columns are NOT NULL, so broadcast_start being present implies
                            // broadcast_duration being present
                            duration: playlist.broadcast_duration.unwrap(),
                        })
                    } else {
                        None
                    },
                    show_id: playlist.show_id,
                })
                .collect(),
        ))
    }

    #[oai(path = "/playlists/:id", method = "get")]
    async fn get(
        &self,
        Path(id): Path<Uuid>,
        Data(data): Data<&ApiData>,
        auth: ApiOptionalAuthorization,
    ) -> Result<GetResponse> {
        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(InternalServerError)?;

        #[derive(sqlx::FromRow)]
        struct PlaylistQueryResult {
            name: String,
            slug: String,
            description: String,
            public: bool,
            created_at: i64,
            last_modified_at: i64,
            show_id: Option<Uuid>,
        }

        let playlist: Option<PlaylistQueryResult> = sqlx::query_as(
            "SELECT name, slug, description, public,
                created_at, last_modified_at, show_id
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

        let broadcast: Option<Broadcast> = sqlx::query_as(
            "SELECT start, duration
                FROM playlist_broadcast
                WHERE playlist_id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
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

        Ok(GetResponse::Playlist(Json(Playlist {
            id,
            name: playlist.name,
            slug: playlist.slug,
            description: playlist.description,
            public: playlist.public,
            broadcast,
            created_at: playlist.created_at,
            last_modified_at: playlist.last_modified_at,
            items,
            queue: queue_items,
            show_id: playlist.show_id,
            dj_ids,
        })))
    }

    #[oai(path = "/playlists/:id", method = "put")]
    async fn update(
        &self,
        id: Path<Uuid>,
        playlist: Json<Playlist>,
        Data(data): Data<&ApiData>,
        auth: ApiAuthorization,
    ) -> Result<UpdateResponse> {
        if id.0 != playlist.id {
            return Ok(UpdateResponse::Error(Json(ErrorMessage {
                error: "request path id does not match request body id".to_string(),
            })));
        }

        let api_key = auth.0.token;
        println!("api_key: {}", api_key);

        todo!()
        // Ok(Json(StatusMessage {
        //     status: "OK".to_string(),
        // }))
    }

    #[oai(path = "/playlists/:id", method = "delete")]
    async fn delete(
        &self,
        Path(playlist_id): Path<Uuid>,
        Data(data): Data<&ApiData>,
        auth: ApiAuthorization,
    ) -> Result<DeleteResponse> {
        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(InternalServerError)?;

        let account_id = "TODO";

        let playlist_id: Option<Uuid> = sqlx::query_as(
            "SELECT id
            FROM playlist_owner
            WHERE playlist_id = $1 AND account_id = $2",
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

        Ok(DeleteResponse::Ok(Json(StatusMessage {
            status: "OK".to_string(),
        })))
    }
}
