use std::collections::{HashMap, HashSet};

use crate::api::error::ApiError;
use crate::api::responses::{ErrorMessage, StatusMessage};
use crate::api::{ApiAuthorization, ApiData, ApiOptionalAuthorization, ApiTags};
use crate::auth::AuthError;
use crate::schema::fingerprint::relation_fingerprint;
use crate::schema::playlist::{
    MaybePublicPlaylist, MaybePublicPlaylistSummary, PaginatedPlaylists, PlannedBroadcast,
    PlaylistDjs, PlaylistDjsWrite, PlaylistItem, PlaylistRead, PlaylistShows, PlaylistShowsWrite,
    PlaylistSummary, PlaylistWrite, PublicPlaylist,
};
use crate::schema::{
    AirBreak, AirBreakWithBackgroundMusic, BasePlaylistItem, Song, SongMetadata, Timestamp,
};
use poem::Result;
use poem::web::Data;
use poem_openapi::{
    ApiResponse, OpenApi,
    param::{Path, Query},
    payload::Json,
};
use uuid::Uuid;

const MAX_PLAYLISTS_PER_PAGE: i64 = 100;

/// Returns the matching error response when authentication fails.
///
/// A bad token is a client error (`401`), while an identity provider outage is
/// an infrastructure error (`503`). Collapsing both into `401` makes clients
/// discard valid tokens during an outage.
macro_rules! auth_error_response {
    ($response:ident, $err:expr) => {
        match $err {
            AuthError::InvalidToken(err) => {
                tracing::warn!(error = %err, "bearer token rejected");
                return Ok($response::Unauthorized(Json(ErrorMessage {
                    error: "not authorized".to_string(),
                })));
            }
            AuthError::IdentityProviderUnavailable(err) => {
                tracing::error!(error = %err, "identity provider unavailable");
                return Ok($response::ServiceUnavailable(Json(ErrorMessage {
                    error: "authentication service unavailable".to_string(),
                })));
            }
        }
    };
}

fn censor_base_playlist_item(base_playlist_item: BasePlaylistItem) -> BasePlaylistItem {
    BasePlaylistItem {
        id: base_playlist_item.id,
        duration_ms: base_playlist_item.duration_ms,
        internal_notes: "".to_string(),
        public_notes: base_playlist_item.public_notes,
        start_offset_ms: base_playlist_item.start_offset_ms,
    }
}

fn censor_song_metadata(song_metadata: SongMetadata) -> SongMetadata {
    SongMetadata {
        artist: song_metadata.artist,
        title: song_metadata.title,
        album: song_metadata.album,
        released: song_metadata.released,
        label: song_metadata.label,
        attributes: HashMap::new(),
    }
}

fn censor_playlist_item(playlist_item: PlaylistItem) -> PlaylistItem {
    match playlist_item {
        PlaylistItem::Song(song) => PlaylistItem::Song(Song {
            base: censor_base_playlist_item(song.base),
            content: censor_song_metadata(song.content),
        }),
        PlaylistItem::AirBreak(air_break) => PlaylistItem::AirBreak(AirBreak {
            base: censor_base_playlist_item(air_break.base),
        }),
        PlaylistItem::AirBreakWithBackgroundMusic(air_break_with_background_music) => {
            PlaylistItem::AirBreakWithBackgroundMusic(AirBreakWithBackgroundMusic {
                base: censor_base_playlist_item(air_break_with_background_music.base),
                content: censor_song_metadata(air_break_with_background_music.content),
            })
        }
    }
}

fn build_link_header(limit: i64, offset: i64, total: i64, owner: Option<Uuid>) -> String {
    let base = "/api/playlists";
    let owner_query = owner.map(|o| format!("&owner={o}")).unwrap_or_default();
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

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum GetResponse {
    #[oai(status = 200)]
    Playlist(Json<MaybePublicPlaylist>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum UpdateResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),

    #[oai(status = 409)]
    Conflict(Json<ErrorMessage>),

    #[oai(status = 422)]
    UnprocessableEntity(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum DeleteResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum GetShowsResponse {
    #[oai(status = 200)]
    Shows(Json<PlaylistShows>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum UpdateShowsResponse {
    #[oai(status = 200)]
    Ok(Json<PlaylistShows>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),

    #[oai(status = 409)]
    Conflict(Json<ErrorMessage>),

    #[oai(status = 422)]
    UnprocessableEntity(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum GetDjsResponse {
    #[oai(status = 200)]
    Djs(Json<PlaylistDjs>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
}

#[derive(ApiResponse)]
enum UpdateDjsResponse {
    #[oai(status = 200)]
    Ok(Json<PlaylistDjs>),

    #[oai(status = 401)]
    Unauthorized(Json<ErrorMessage>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),

    #[oai(status = 409)]
    Conflict(Json<ErrorMessage>),

    #[oai(status = 422)]
    UnprocessableEntity(Json<ErrorMessage>),

    #[oai(status = 503)]
    ServiceUnavailable(Json<ErrorMessage>),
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
                Some(match data.auth_state.authorize_account(bearer).await {
                    Ok(account_id) => account_id,
                    Err(err) => auth_error_response!(ListResponse, err),
                })
            }
            ApiOptionalAuthorization::NoAuth => None,
        };

        let pg_pool = &data.pg_pool;

        let limit = limit.unwrap_or(20).clamp(1, MAX_PLAYLISTS_PER_PAGE);
        let offset = offset.unwrap_or(0).max(0);

        if let Some(owner) = owner {
            let authorized = account_id == Some(owner);

            if !authorized {
                return Ok(ListResponse::Forbidden(Json(ErrorMessage {
                    error: "not authorized".to_string(),
                })));
            }

            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)
                 FROM playlist
                 JOIN playlist_member ON playlist_member.playlist_id = playlist.id
                 WHERE playlist_member.account_id = $1::uuid
                   AND playlist_member.role = 'owner'",
            )
            .bind(owner)
            .fetch_one(pg_pool)
            .await
            .map_err(ApiError::from)?;

            #[derive(sqlx::FromRow)]
            struct PlaylistSummaryRow {
                id: Uuid,
                fingerprint: String,
                name: String,
                slug: Option<String>,
                public: bool,
                created_at: Timestamp,
                last_modified_at: Timestamp,
                planned_broadcast_start: Option<Timestamp>,
                planned_broadcast_station_id: Option<Uuid>,
                planned_broadcast_duration_ms: Option<i64>,
                show_count: i64,
            }

            let items: Vec<MaybePublicPlaylistSummary> = sqlx::query_as(
                "SELECT
                    playlist.id, playlist.fingerprint, playlist.name, playlist.slug,
                    playlist.public, playlist.created_at,
                    playlist.last_modified_at,
                    playlist_planned_broadcast.start AS planned_broadcast_start,
                    playlist_planned_broadcast.station_id AS planned_broadcast_station_id,
                    playlist_planned_broadcast.duration_ms AS planned_broadcast_duration_ms,
                    (SELECT COUNT(*) FROM playlist_show WHERE playlist_show.playlist_id = playlist.id) AS show_count
                FROM playlist
                LEFT JOIN playlist_planned_broadcast ON playlist_planned_broadcast.playlist_id = playlist.id
                JOIN playlist_member ON playlist_member.playlist_id = playlist.id
                WHERE playlist_member.account_id = $1::uuid
                  AND playlist_member.role = 'owner'
                ORDER BY playlist.last_modified_at DESC, playlist.id DESC
                LIMIT $2 OFFSET $3",
            )
            .bind(owner)
            .bind(limit)
            .bind(offset)
            .fetch_all(pg_pool)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|row: PlaylistSummaryRow| {
                let planned_broadcast =
                    row.planned_broadcast_start
                        .map(|start| PlannedBroadcast {
                            start,
                            station_id: row.planned_broadcast_station_id,
                            duration_ms: row.planned_broadcast_duration_ms.expect(
                                "duration_ms is non-null when a planned broadcast exists",
                            ),
                        });
                MaybePublicPlaylistSummary::PlaylistSummary(PlaylistSummary {
                    id: row.id,
                    fingerprint: row.fingerprint,
                    name: row.name,
                    slug: row.slug,
                    public: row.public,
                    created_at: row.created_at,
                    last_modified_at: row.last_modified_at,
                    planned_broadcast,
                    show_count: row.show_count,
                })
            })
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
            let total: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM playlist WHERE playlist.public = TRUE")
                    .fetch_one(pg_pool)
                    .await
                    .map_err(ApiError::from)?;

            let items: Vec<MaybePublicPlaylistSummary> = sqlx::query_as(
                "SELECT
                    playlist.id, playlist.name, playlist.slug,
                    (SELECT COUNT(*) FROM playlist_show WHERE playlist_show.playlist_id = playlist.id) AS show_count
                FROM playlist
                WHERE playlist.public = TRUE
                ORDER BY (SELECT MIN(playlist_planned_broadcast.start) FROM playlist_planned_broadcast WHERE playlist_planned_broadcast.playlist_id = playlist.id) DESC NULLS LAST, playlist.id DESC
                LIMIT $1 OFFSET $2",
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pg_pool)
            .await
            .map_err(ApiError::from)?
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
                Some(match data.auth_state.authorize_account(bearer).await {
                    Ok(account_id) => account_id,
                    Err(err) => auth_error_response!(GetResponse, err),
                })
            }
            ApiOptionalAuthorization::NoAuth => None,
        };

        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(ApiError::from)?;

        let authorized = if let Some(account_id) = account_id {
            let authorized: bool = sqlx::query_scalar(
                "SELECT
                    EXISTS (SELECT 1 FROM playlist_member WHERE playlist_id = $1::uuid AND account_id = $2::uuid)",
            )
            .bind(id)
            .bind(account_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            authorized
        } else {
            false
        };

        if authorized {
            #[derive(sqlx::FromRow)]
            struct PlaylistQueryResult {
                fingerprint: String,
                name: String,
                slug: Option<String>,
                description: String,
                public: bool,
                created_at: Timestamp,
                last_modified_at: Timestamp,
            }

            let playlist: PlaylistQueryResult = sqlx::query_as(
                "SELECT fingerprint, name, slug, description, public,
                    created_at, last_modified_at
                FROM playlist
                WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            let dj_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT dj_id
                    FROM playlist_dj
                    WHERE playlist_id = $1
                    ORDER BY dj_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let show_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT show_id
                    FROM playlist_show
                    WHERE playlist_id = $1
                    ORDER BY show_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let planned_broadcast: Option<PlannedBroadcast> = sqlx::query_as(
                "SELECT start, station_id, duration_ms
                    FROM playlist_planned_broadcast
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            let items: Vec<PlaylistItem> = sqlx::query_as(
                "SELECT content
                    FROM playlist_item
                    WHERE playlist_id = $1
                    ORDER BY playlist_position, item_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(sqlx::types::Json(x),)| x)
            .collect();

            let queue_items: Vec<PlaylistItem> = sqlx::query_as(
                "SELECT content
                    FROM playlist_queue_item
                    WHERE playlist_id = $1
                    ORDER BY playlist_position, item_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(sqlx::types::Json(x),)| x)
            .collect();

            tx.commit().await.map_err(ApiError::from)?;

            let shows_fingerprint = relation_fingerprint(&show_ids);
            let djs_fingerprint = relation_fingerprint(&dj_ids);
            let playlist = PlaylistRead {
                id,
                fingerprint: playlist.fingerprint,
                name: playlist.name,
                slug: playlist.slug,
                description: playlist.description,
                public: playlist.public,
                planned_broadcast,
                created_at: playlist.created_at,
                last_modified_at: playlist.last_modified_at,
                items,
                queue: queue_items,
                show_ids,
                shows_fingerprint,
                dj_ids,
                djs_fingerprint,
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
            .map_err(ApiError::from)?;

            let Some(playlist) = playlist else {
                return Ok(GetResponse::NotFound(Json(ErrorMessage {
                    error: "playlist not found".to_string(),
                })));
            };

            let dj_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT dj_id
                    FROM playlist_dj
                    WHERE playlist_id = $1
                    ORDER BY dj_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let show_ids: Vec<Uuid> = sqlx::query_as(
                "SELECT show_id
                    FROM playlist_show
                    WHERE playlist_id = $1
                    ORDER BY show_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(x,)| x)
            .collect();

            let planned_broadcast: Option<PlannedBroadcast> = sqlx::query_as(
                "SELECT start, station_id, duration_ms
                    FROM playlist_planned_broadcast
                    WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            let items: Vec<PlaylistItem> = sqlx::query_as(
                "SELECT content
                    FROM playlist_item
                    WHERE playlist_id = $1
                    ORDER BY playlist_position, item_id",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?
            .into_iter()
            .map(|(sqlx::types::Json(x),)| x)
            .map(censor_playlist_item)
            .collect();

            tx.commit().await.map_err(ApiError::from)?;

            let shows_fingerprint = relation_fingerprint(&show_ids);
            let djs_fingerprint = relation_fingerprint(&dj_ids);
            let public_playlist = PublicPlaylist {
                id,
                name: playlist.name,
                slug: playlist.slug,
                description: playlist.description,
                planned_broadcast,
                items,
                show_ids,
                shows_fingerprint,
                dj_ids,
                djs_fingerprint,
            };
            let result = MaybePublicPlaylist::PublicPlaylist(public_playlist);
            Ok(GetResponse::Playlist(Json(result)))
        }
    }

    #[oai(path = "/playlists/:id/shows", method = "get")]
    async fn get_shows(
        &self,
        Path(id): Path<Uuid>,
        Data(data): Data<&ApiData>,
        auth: ApiOptionalAuthorization,
    ) -> Result<GetShowsResponse> {
        let account_id = match auth {
            ApiOptionalAuthorization::ApiAuthorization(ApiAuthorization(bearer)) => {
                Some(match data.auth_state.authorize_account(bearer).await {
                    Ok(account_id) => account_id,
                    Err(err) => auth_error_response!(GetShowsResponse, err),
                })
            }
            ApiOptionalAuthorization::NoAuth => None,
        };

        let mut tx = data.pg_pool.begin().await.map_err(ApiError::from)?;

        let authorized = if let Some(account_id) = account_id {
            sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM playlist_member
                    WHERE playlist_id = $1::uuid AND account_id = $2::uuid
                )",
            )
            .bind(id)
            .bind(account_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?
        } else {
            false
        };

        if !authorized {
            let public: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM playlist
                    WHERE id = $1::uuid AND public = TRUE
                )",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            if !public {
                return Ok(GetShowsResponse::NotFound(Json(ErrorMessage {
                    error: "playlist not found".to_string(),
                })));
            }
        }

        let show_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT show_id
             FROM playlist_show
             WHERE playlist_id = $1::uuid
             ORDER BY show_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        tx.commit().await.map_err(ApiError::from)?;

        Ok(GetShowsResponse::Shows(Json(PlaylistShows {
            fingerprint: relation_fingerprint(&show_ids),
            show_ids,
        })))
    }

    #[oai(path = "/playlists/:id/shows", method = "put")]
    async fn update_shows(
        &self,
        Path(id): Path<Uuid>,
        playlist: Json<PlaylistShowsWrite>,
        Data(data): Data<&ApiData>,
        ApiAuthorization(bearer): ApiAuthorization,
    ) -> Result<UpdateShowsResponse> {
        let account_id = match data.auth_state.authorize_account(bearer).await {
            Ok(account_id) => account_id,
            Err(err) => auth_error_response!(UpdateShowsResponse, err),
        };

        if let Err(msg) = crate::schema::limits::validate_playlist_shows_limits(&playlist.show_ids)
        {
            return Ok(UpdateShowsResponse::Error(Json(ErrorMessage {
                error: msg,
            })));
        }

        if let Err(msg) = crate::schema::playlist::validate_unique_show_ids(&playlist.show_ids) {
            return Ok(UpdateShowsResponse::UnprocessableEntity(Json(
                ErrorMessage { error: msg },
            )));
        }

        let show_ids = playlist.show_ids.clone();
        let mut tx = data.pg_pool.begin().await.map_err(ApiError::from)?;

        // Serialize relation writes on the playlist row, matching the lock
        // order used by the document PUT.
        let existing: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM playlist WHERE id = $1::uuid FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ApiError::from)?;

        if existing.is_none() {
            return Ok(UpdateShowsResponse::NotFound(Json(ErrorMessage {
                error: "playlist not found".to_string(),
            })));
        }

        let can_edit: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM playlist_member
                WHERE playlist_id = $1::uuid
                  AND account_id = $2::uuid
                  AND role IN ('owner', 'editor')
            )",
        )
        .bind(id)
        .bind(account_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        if !can_edit {
            return Ok(UpdateShowsResponse::NotFound(Json(ErrorMessage {
                error: "playlist not found".to_string(),
            })));
        }

        let current_show_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT show_id
             FROM playlist_show
             WHERE playlist_id = $1::uuid
             ORDER BY show_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        let current_fingerprint = relation_fingerprint(&current_show_ids);
        let current_set: HashSet<Uuid> = current_show_ids.iter().copied().collect();
        let desired_set: HashSet<Uuid> = show_ids.iter().copied().collect();

        // A retry of an already-applied write may carry the previous
        // fingerprint; treat an identical desired set as a successful no-op.
        if current_set != desired_set {
            if playlist.last_sync_fingerprint.as_deref() != Some(current_fingerprint.as_str()) {
                return Ok(UpdateShowsResponse::Conflict(Json(ErrorMessage {
                    error: "playlist shows have been modified since last sync".to_string(),
                })));
            }

            let unowned: Vec<Uuid> = sqlx::query_scalar(
                "SELECT ids.id
                 FROM UNNEST($1::uuid[]) AS ids (id)
                 WHERE NOT EXISTS (
                     SELECT 1
                     FROM radio_show_member
                     WHERE radio_show_member.show_id = ids.id
                       AND radio_show_member.account_id = $2::uuid
                       AND radio_show_member.role IN ('owner', 'editor')
                 )
                 ORDER BY ids.id",
            )
            .bind(&show_ids)
            .bind(account_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            if !unowned.is_empty() {
                let offending = unowned
                    .iter()
                    .map(|show_id| format!("show={show_id}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Ok(UpdateShowsResponse::UnprocessableEntity(Json(
                    ErrorMessage {
                        error: format!(
                            "caller does not have edit access to referenced resources: {offending}"
                        ),
                    },
                )));
            }

            sqlx::query("DELETE FROM playlist_show WHERE playlist_id = $1::uuid")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(ApiError::from)?;

            if !show_ids.is_empty() {
                sqlx::query(
                    "INSERT INTO playlist_show (playlist_id, show_id)
                     SELECT $1::uuid, show_id
                     FROM UNNEST($2::uuid[]) AS show (show_id)",
                )
                .bind(id)
                .bind(&show_ids)
                .execute(&mut *tx)
                .await
                .map_err(ApiError::from)?;
            }
        }

        tx.commit().await.map_err(ApiError::from)?;

        Ok(UpdateShowsResponse::Ok(Json(PlaylistShows {
            fingerprint: relation_fingerprint(&show_ids),
            show_ids,
        })))
    }

    #[oai(path = "/playlists/:id/djs", method = "get")]
    async fn get_djs(
        &self,
        Path(id): Path<Uuid>,
        Data(data): Data<&ApiData>,
        auth: ApiOptionalAuthorization,
    ) -> Result<GetDjsResponse> {
        let account_id = match auth {
            ApiOptionalAuthorization::ApiAuthorization(ApiAuthorization(bearer)) => {
                Some(match data.auth_state.authorize_account(bearer).await {
                    Ok(account_id) => account_id,
                    Err(err) => auth_error_response!(GetDjsResponse, err),
                })
            }
            ApiOptionalAuthorization::NoAuth => None,
        };

        let mut tx = data.pg_pool.begin().await.map_err(ApiError::from)?;

        let authorized = if let Some(account_id) = account_id {
            sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM playlist_member
                    WHERE playlist_id = $1::uuid AND account_id = $2::uuid
                )",
            )
            .bind(id)
            .bind(account_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?
        } else {
            false
        };

        if !authorized {
            let public: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM playlist
                    WHERE id = $1::uuid AND public = TRUE
                )",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            if !public {
                return Ok(GetDjsResponse::NotFound(Json(ErrorMessage {
                    error: "playlist not found".to_string(),
                })));
            }
        }

        let dj_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT dj_id
             FROM playlist_dj
             WHERE playlist_id = $1::uuid
             ORDER BY dj_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        tx.commit().await.map_err(ApiError::from)?;

        Ok(GetDjsResponse::Djs(Json(PlaylistDjs {
            fingerprint: relation_fingerprint(&dj_ids),
            dj_ids,
        })))
    }

    #[oai(path = "/playlists/:id/djs", method = "put")]
    async fn update_djs(
        &self,
        Path(id): Path<Uuid>,
        playlist: Json<PlaylistDjsWrite>,
        Data(data): Data<&ApiData>,
        ApiAuthorization(bearer): ApiAuthorization,
    ) -> Result<UpdateDjsResponse> {
        let account_id = match data.auth_state.authorize_account(bearer).await {
            Ok(account_id) => account_id,
            Err(err) => auth_error_response!(UpdateDjsResponse, err),
        };

        if let Err(msg) = crate::schema::limits::validate_playlist_djs_limits(&playlist.dj_ids) {
            return Ok(UpdateDjsResponse::Error(Json(ErrorMessage { error: msg })));
        }

        if let Err(msg) = crate::schema::playlist::validate_unique_dj_ids(&playlist.dj_ids) {
            return Ok(UpdateDjsResponse::UnprocessableEntity(Json(ErrorMessage {
                error: msg,
            })));
        }

        let dj_ids = playlist.dj_ids.clone();
        let mut tx = data.pg_pool.begin().await.map_err(ApiError::from)?;

        let existing: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM playlist WHERE id = $1::uuid FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ApiError::from)?;

        if existing.is_none() {
            return Ok(UpdateDjsResponse::NotFound(Json(ErrorMessage {
                error: "playlist not found".to_string(),
            })));
        }

        let can_edit: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM playlist_member
                WHERE playlist_id = $1::uuid
                  AND account_id = $2::uuid
                  AND role IN ('owner', 'editor')
            )",
        )
        .bind(id)
        .bind(account_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        if !can_edit {
            return Ok(UpdateDjsResponse::NotFound(Json(ErrorMessage {
                error: "playlist not found".to_string(),
            })));
        }

        let current_dj_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT dj_id
             FROM playlist_dj
             WHERE playlist_id = $1::uuid
             ORDER BY dj_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        let current_fingerprint = relation_fingerprint(&current_dj_ids);
        let current_set: HashSet<Uuid> = current_dj_ids.iter().copied().collect();
        let desired_set: HashSet<Uuid> = dj_ids.iter().copied().collect();

        if current_set != desired_set {
            if playlist.last_sync_fingerprint.as_deref() != Some(current_fingerprint.as_str()) {
                return Ok(UpdateDjsResponse::Conflict(Json(ErrorMessage {
                    error: "playlist djs have been modified since last sync".to_string(),
                })));
            }

            let unowned: Vec<Uuid> = sqlx::query_scalar(
                "SELECT ids.id
                 FROM UNNEST($1::uuid[]) AS ids (id)
                 WHERE NOT EXISTS (
                     SELECT 1
                     FROM dj_member
                     WHERE dj_member.dj_id = ids.id
                       AND dj_member.account_id = $2::uuid
                       AND dj_member.role IN ('owner', 'editor')
                 )
                 ORDER BY ids.id",
            )
            .bind(&dj_ids)
            .bind(account_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            if !unowned.is_empty() {
                let offending = unowned
                    .iter()
                    .map(|dj_id| format!("dj={dj_id}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Ok(UpdateDjsResponse::UnprocessableEntity(Json(ErrorMessage {
                    error: format!(
                        "caller does not have edit access to referenced resources: {offending}"
                    ),
                })));
            }

            sqlx::query("DELETE FROM playlist_dj WHERE playlist_id = $1::uuid")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(ApiError::from)?;

            if !dj_ids.is_empty() {
                sqlx::query(
                    "INSERT INTO playlist_dj (playlist_id, dj_id)
                     SELECT $1::uuid, dj_id
                     FROM UNNEST($2::uuid[]) AS dj (dj_id)",
                )
                .bind(id)
                .bind(&dj_ids)
                .execute(&mut *tx)
                .await
                .map_err(ApiError::from)?;
            }
        }

        tx.commit().await.map_err(ApiError::from)?;

        Ok(UpdateDjsResponse::Ok(Json(PlaylistDjs {
            fingerprint: relation_fingerprint(&dj_ids),
            dj_ids,
        })))
    }

    #[oai(path = "/playlists/:id", method = "put")]
    async fn update(
        &self,
        id: Path<Uuid>,
        playlist: Json<PlaylistWrite>,
        Data(data): Data<&ApiData>,
        ApiAuthorization(bearer): ApiAuthorization,
    ) -> Result<UpdateResponse> {
        if id.0 != playlist.id {
            return Ok(UpdateResponse::Error(Json(ErrorMessage {
                error: "request path id does not match request body id".to_string(),
            })));
        }

        let account_id = match data.auth_state.authorize_account(bearer).await {
            Ok(account_id) => account_id,
            Err(err) => auth_error_response!(UpdateResponse, err),
        };

        if let Err(msg) = crate::schema::slug::validate_slug_opt(&playlist.slug) {
            return Ok(UpdateResponse::Error(Json(ErrorMessage { error: msg })));
        }

        if let Err(msg) = crate::schema::limits::validate_playlist_limits(&playlist) {
            return Ok(UpdateResponse::Error(Json(ErrorMessage { error: msg })));
        }

        if let Err(msg) = playlist.validate_item_ids() {
            return Ok(UpdateResponse::Error(Json(ErrorMessage { error: msg })));
        }

        let fingerprint = playlist.fingerprint();
        if playlist.fingerprint != fingerprint {
            return Ok(UpdateResponse::Error(Json(ErrorMessage {
                error: "playlist fingerprint does not match playlist content".to_string(),
            })));
        }

        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(ApiError::from)?;

        // Lock the existing row so concurrent PUTs to the same playlist
        // serialize, and check edit access and the last synced fingerprint
        // while the lock is held. A missing row means the caller may create it.
        let existing: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, fingerprint FROM playlist WHERE id = $1::uuid FOR UPDATE")
                .bind(playlist.id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ApiError::from)?;

        if let Some((_, current_fingerprint)) = existing {
            let can_edit: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM playlist_member
                    WHERE playlist_id = $1::uuid
                      AND account_id = $2::uuid
                      AND role IN ('owner', 'editor')
                )",
            )
            .bind(playlist.id)
            .bind(account_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::from)?;

            if !can_edit {
                return Ok(UpdateResponse::NotFound(Json(ErrorMessage {
                    error: "playlist not found".to_string(),
                })));
            }

            // A null lastSyncFingerprint is only valid when creating a new
            // playlist; updating an existing one requires the stored value.
            if playlist.last_sync_fingerprint.as_deref() != Some(current_fingerprint.as_str()) {
                return Ok(UpdateResponse::Conflict(Json(ErrorMessage {
                    error: "playlist has been modified since last sync".to_string(),
                })));
            }
        }

        // Every station the playlist refers to must have the caller as an
        // owner or editor. Missing rows are reported here too, since they
        // cannot have members. Show and DJ relations are managed through
        // their own endpoints.
        let station_ids: Vec<Uuid> = playlist
            .planned_broadcast
            .iter()
            .filter_map(|broadcast| broadcast.station_id)
            .collect();

        let unowned_stations: Vec<Uuid> = sqlx::query_scalar(
            "SELECT ids.id
             FROM UNNEST($1::uuid[]) AS ids (id)
             WHERE NOT EXISTS (
                 SELECT 1
                 FROM radio_station_member
                 WHERE radio_station_member.station_id = ids.id
                   AND radio_station_member.account_id = $2::uuid
                   AND radio_station_member.role IN ('owner', 'editor')
             )
             ORDER BY ids.id",
        )
        .bind(&station_ids)
        .bind(account_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        if !unowned_stations.is_empty() {
            let offending = unowned_stations
                .iter()
                .map(|id| format!("station={id}"))
                .collect::<Vec<_>>()
                .join(", ");
            return Ok(UpdateResponse::UnprocessableEntity(Json(ErrorMessage {
                error: format!(
                    "caller does not have edit access to referenced resources: {offending}"
                ),
            })));
        }

        // Upsert the playlist row. Both timestamps are assigned by the server:
        // `created_at` is set on insert and preserved on update (it is not in
        // the conflict branch), while `last_modified_at` is refreshed on every
        // write. The edit-access predicate in the conflict branch also protects
        // against losing the race with a concurrent create by a different
        // account.
        let upserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO playlist (id, name, slug, description, public, fingerprint, created_at, last_modified_at)
             VALUES ($1::uuid, $2, $3, $4, $5, $6, now(), now())
             ON CONFLICT (id) DO UPDATE SET
                 name = EXCLUDED.name,
                 slug = EXCLUDED.slug,
                 description = EXCLUDED.description,
                 public = EXCLUDED.public,
                 fingerprint = EXCLUDED.fingerprint,
                 last_modified_at = now()
             WHERE EXISTS (
                 SELECT 1
                 FROM playlist_member
                 WHERE playlist_member.playlist_id = EXCLUDED.id
                   AND playlist_member.account_id = $7::uuid
                   AND playlist_member.role IN ('owner', 'editor')
             )
             RETURNING id",
        )
        .bind(playlist.id)
        .bind(&playlist.name)
        .bind(&playlist.slug)
        .bind(&playlist.description)
        .bind(playlist.public)
        .bind(fingerprint)
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        if upserted.is_none() {
            return Ok(UpdateResponse::NotFound(Json(ErrorMessage {
                error: "playlist not found".to_string(),
            })));
        }

        sqlx::query("INSERT INTO account (id) VALUES ($1::uuid) ON CONFLICT (id) DO NOTHING")
            .bind(account_id)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;

        sqlx::query(
            "INSERT INTO playlist_member (playlist_id, account_id, role) VALUES ($1::uuid, $2::uuid, 'owner') ON CONFLICT DO NOTHING",
        )
        .bind(playlist.id)
        .bind(account_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::from)?;

        // Replace the child rows in place; the parent is never deleted, so
        // concurrent readers never observe a missing playlist and existing
        // members (including an editor who performed this update) are
        // preserved.
        sqlx::query("DELETE FROM playlist_planned_broadcast WHERE playlist_id = $1::uuid")
            .bind(playlist.id)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;

        sqlx::query("DELETE FROM playlist_item WHERE playlist_id = $1::uuid")
            .bind(playlist.id)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;

        sqlx::query("DELETE FROM playlist_queue_item WHERE playlist_id = $1::uuid")
            .bind(playlist.id)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;

        if let Some(broadcast) = playlist.planned_broadcast.as_ref() {
            sqlx::query(
                "INSERT INTO playlist_planned_broadcast (playlist_id, start, station_id, duration_ms)
                 VALUES ($1::uuid, $2, $3::uuid, $4)",
            )
            .bind(playlist.id)
            .bind(broadcast.start)
            .bind(broadcast.station_id)
            .bind(broadcast.duration_ms)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;
        }

        if !playlist.items.is_empty() {
            let item_ids: Vec<Uuid> = playlist.items.iter().map(PlaylistItem::id).collect();
            let contents: Vec<sqlx::types::Json<&PlaylistItem>> =
                playlist.items.iter().map(sqlx::types::Json).collect();
            let positions: Vec<i32> = (0..playlist.items.len() as i32).collect();

            sqlx::query(
                "INSERT INTO playlist_item (playlist_id, item_id, content, playlist_position)
                 SELECT $1::uuid, item_id, content, position
                 FROM UNNEST($2::uuid[], $3::jsonb[], $4::integer[]) AS item (item_id, content, position)",
            )
            .bind(playlist.id)
            .bind(item_ids)
            .bind(contents)
            .bind(positions)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;
        }

        if !playlist.queue.is_empty() {
            let item_ids: Vec<Uuid> = playlist.queue.iter().map(PlaylistItem::id).collect();
            let contents: Vec<sqlx::types::Json<&PlaylistItem>> =
                playlist.queue.iter().map(sqlx::types::Json).collect();
            let positions: Vec<i32> = (0..playlist.queue.len() as i32).collect();

            sqlx::query(
                "INSERT INTO playlist_queue_item (playlist_id, item_id, content, playlist_position)
                 SELECT $1::uuid, item_id, content, position
                 FROM UNNEST($2::uuid[], $3::jsonb[], $4::integer[]) AS item (item_id, content, position)",
            )
            .bind(playlist.id)
            .bind(item_ids)
            .bind(contents)
            .bind(positions)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::from)?;
        }

        tx.commit().await.map_err(ApiError::from)?;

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
        let account_id = match data.auth_state.authorize_account(bearer).await {
            Ok(account_id) => account_id,
            Err(err) => auth_error_response!(DeleteResponse, err),
        };

        let pg_pool = &data.pg_pool;

        let mut tx = pg_pool.begin().await.map_err(ApiError::from)?;

        let playlist_id: Option<Uuid> = sqlx::query_as(
            "SELECT playlist_id
            FROM playlist_member
            WHERE playlist_id = $1::uuid
              AND account_id = $2::uuid
              AND role = 'owner'",
        )
        .bind(playlist_id)
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ApiError::from)?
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
            .map_err(ApiError::from)?;

        tx.commit().await.map_err(ApiError::from)?;

        Ok(DeleteResponse::Ok(Json(StatusMessage {
            status: "OK".to_string(),
        })))
    }
}
