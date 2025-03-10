use crate::api::responses::{ErrorMessage, StatusMessage};
use poem::Result;
use poem_openapi::{ApiResponse, Object, OpenApi, Tags, Union, param::Path, payload::Json};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Tags)]
enum ApiTags {
    Playlists,
}

#[derive(Object)]
struct BasePlaylistItem {
    id: u64,
    seconds: u32,
    notes: String,
}

#[derive(Object)]
struct SongMetadata {
    artist: String,
    title: String,
    album: String,
    released: String,
    label: String,

    attributes: HashMap<String, String>,
}

#[derive(Object)]
struct Song {
    #[oai(flatten)]
    base: BasePlaylistItem,

    content: SongMetadata,
}

#[derive(Object)]
struct AirBreak {
    #[oai(flatten)]
    base: BasePlaylistItem,
}

#[derive(Object)]
struct AirBreakWithBackgroundMusic {
    #[oai(flatten)]
    base: BasePlaylistItem,

    content: SongMetadata,
}

#[derive(Union)]
#[oai(discriminator_name = "tag")]
enum PlaylistItem {
    Song(Song),
    AirBreak(AirBreak),
    AirBreakWithBackgroundMusic(AirBreakWithBackgroundMusic),
}

#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct Playlist {
    id: Uuid,

    name: String,
    slug: String,
    description: String,
    items: Vec<PlaylistItem>,

    public_until_index: Option<u32>,
    broadcast_start: Option<u64>,
    created_at: u64,
    last_modified_at: u64,

    show_id: Option<Uuid>,

    dj_ids: Vec<Uuid>,
}

#[derive(ApiResponse)]
enum GetResponse {
    #[oai(status = 200)]
    Playlist(Json<Playlist>),

    #[oai(status = 404)]
    NotFound(Json<ErrorMessage>),
}

pub struct PlaylistApi;

#[OpenApi(tag = "ApiTags::Playlists")]
impl PlaylistApi {
    #[oai(path = "/playlists", method = "get")]
    async fn get_all(&self) -> Result<Json<Vec<Playlist>>> {
        Ok(Json(vec![]))
    }

    #[oai(path = "/playlists/:id", method = "get")]
    async fn get(&self, id: Path<Uuid>) -> Result<GetResponse> {
        todo!()
    }

    #[oai(path = "/playlists/:id", method = "put")]
    async fn update(&self, id: Path<Uuid>, update: Json<Playlist>) -> Result<Json<StatusMessage>> {
        todo!()
    }

    #[oai(path = "/playlists/:id", method = "delete")]
    async fn delete(&self, id: Path<Uuid>) -> Result<Json<StatusMessage>> {
        todo!()
    }
}
