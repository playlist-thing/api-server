use poem_openapi::{Object, Union};
use sqlx::types::chrono::{DateTime, Utc};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Object, Clone, serde::Deserialize, serde::Serialize)]
#[oai(rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub struct BasePlaylistItem {
    pub duration_ms: i64,
    pub internal_notes: String,
    pub public_notes: String,

    /// Playback start offset within the item, in milliseconds.
    ///
    /// Only meaningful for items in a playlist's `items`, not its `queue`.
    pub start_offset_ms: Option<i64>,
}

#[derive(Object, Clone, serde::Deserialize, serde::Serialize)]
pub struct SongMetadata {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub released: String,
    pub label: String,

    pub attributes: HashMap<String, String>,
}

#[derive(Object, Clone, serde::Deserialize, serde::Serialize)]
pub struct Song {
    #[oai(flatten)]
    #[serde(flatten)]
    pub base: BasePlaylistItem,

    pub content: SongMetadata,
}

#[derive(Object, Clone, serde::Deserialize, serde::Serialize)]
pub struct AirBreak {
    #[oai(flatten)]
    #[serde(flatten)]
    pub base: BasePlaylistItem,
}

#[derive(Object, Clone, serde::Deserialize, serde::Serialize)]
pub struct AirBreakWithBackgroundMusic {
    #[oai(flatten)]
    #[serde(flatten)]
    pub base: BasePlaylistItem,

    pub content: SongMetadata,
}

#[derive(Union, Clone, serde::Deserialize, serde::Serialize)]
#[oai(discriminator_name = "tag")]
#[serde(tag = "tag")]
pub enum PlaylistItem {
    Song(Song),
    AirBreak(AirBreak),
    AirBreakWithBackgroundMusic(AirBreakWithBackgroundMusic),
}

#[derive(Object, Clone, sqlx::FromRow)]
#[oai(rename_all = "camelCase")]
pub struct Broadcast {
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt")]
    pub start: DateTime<Utc>,
    pub station_id: Option<Uuid>,
}

/// Playlist data accepted by the /playlists/:id API endpoint.
///
/// Timestamps are assigned by the server and are not part of the write payload.
#[derive(Object, Clone)]
#[oai(rename_all = "camelCase")]
pub struct PlaylistWrite {
    pub id: Uuid,

    pub name: String,
    #[oai(validator(pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$", max_length = 64))]
    pub slug: Option<String>,
    pub description: String,
    pub public: bool,
    pub broadcasts: Vec<Broadcast>,
    pub broadcast_duration_ms: i64,

    pub items: Vec<PlaylistItem>,
    pub queue: Vec<PlaylistItem>,

    pub show_ids: Vec<Uuid>,

    pub dj_ids: Vec<Uuid>,
}

/// Playlist data returned by the /playlists/:id API endpoint when authenticated
#[derive(Object, Clone)]
#[oai(rename_all = "camelCase")]
pub struct PlaylistRead {
    pub id: Uuid,

    /// SHA-256 fingerprint of the syncable content.
    ///
    /// Identical to the web client's `playlistFingerprint`, so clients can
    /// compare their local copy with this one to detect out-of-sync playlists.
    pub fingerprint: String,

    pub name: String,
    #[oai(validator(pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$", max_length = 64))]
    pub slug: Option<String>,
    pub description: String,
    pub public: bool,
    pub broadcasts: Vec<Broadcast>,
    pub broadcast_duration_ms: i64,
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt")]
    pub created_at: DateTime<Utc>,
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt")]
    pub last_modified_at: DateTime<Utc>,

    pub items: Vec<PlaylistItem>,
    pub queue: Vec<PlaylistItem>,

    pub show_ids: Vec<Uuid>,

    pub dj_ids: Vec<Uuid>,
}

/// Playlist data returned by /playlists/:id API endpoint when not authenticated
#[derive(Object)]
#[oai(rename_all = "camelCase")]
pub struct PublicPlaylist {
    pub id: Uuid,

    pub name: String,
    #[oai(validator(pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$", max_length = 64))]
    pub slug: Option<String>,
    pub description: String,
    pub broadcasts: Vec<Broadcast>,
    pub broadcast_duration_ms: i64,

    pub items: Vec<PlaylistItem>,

    pub show_ids: Vec<Uuid>,

    pub dj_ids: Vec<Uuid>,
}

#[derive(Union)]
pub enum MaybePublicPlaylist {
    Playlist(PlaylistRead),
    PublicPlaylist(PublicPlaylist),
}

/// Summarized playlist data returned by /playlists API endpoint when authenticated
#[derive(Object, sqlx::FromRow)]
#[oai(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: Uuid,

    pub name: String,
    #[oai(validator(pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$", max_length = 64))]
    pub slug: Option<String>,
    pub public: bool,
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt")]
    pub created_at: DateTime<Utc>,
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt")]
    pub last_modified_at: DateTime<Utc>,

    pub broadcast_count: i64,
    pub show_count: i64,
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt_opt")]
    pub first_broadcast_start: Option<DateTime<Utc>>,
}

/// Summarized playlist data returned by /playlists API endpoint when not authenticated
#[derive(Object, sqlx::FromRow)]
#[oai(rename_all = "camelCase")]
pub struct PublicPlaylistSummary {
    pub id: Uuid,

    pub name: String,
    #[oai(validator(pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$", max_length = 64))]
    pub slug: Option<String>,

    pub broadcast_count: i64,
    pub show_count: i64,
    #[oai(serialize_with = "crate::schema::datetime::serialize_dt_opt")]
    pub first_broadcast_start: Option<DateTime<Utc>>,
}

#[derive(Union)]
pub enum MaybePublicPlaylistSummary {
    PlaylistSummary(PlaylistSummary),
    PublicPlaylistSummary(PublicPlaylistSummary),
}

#[derive(Object)]
#[oai(rename_all = "camelCase")]
pub struct PaginatedPlaylists {
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<MaybePublicPlaylistSummary>,
}
