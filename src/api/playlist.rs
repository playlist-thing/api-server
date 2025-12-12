use crate::api::responses::{ErrorMessage, StatusMessage};
use crate::api::{ApiAuthorization, ApiOptionalAuthorization, ApiTags};
use poem::Result;
use poem::web::Data;
use poem_openapi::{ApiResponse, Object, OpenApi, Union, param::Path, payload::Json};
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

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
struct Broadcast {
    start: u64,
    duration: u64,
}

#[derive(Object)]
#[oai(rename_all = "camelCase")]
struct Playlist {
    id: Uuid,

    name: String,
    slug: String,
    description: String,
    public: bool,
    broadcast: Option<Broadcast>,
    created_at: u64,
    last_modified_at: u64,

    items: Vec<PlaylistItem>,
    queue: Vec<PlaylistItem>,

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

#[derive(ApiResponse)]
enum UpdateResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 400)]
    Error(Json<ErrorMessage>),
}

pub struct PlaylistApi;

#[OpenApi(tag = "ApiTags::Playlists")]
impl PlaylistApi {
    #[oai(path = "/playlists", method = "get")]
    async fn get_all(
        &self,
        data: Data<&PgPool>,
        auth: ApiOptionalAuthorization,
    ) -> Result<Json<Vec<Playlist>>> {
        Ok(Json(vec![]))
    }

    #[oai(path = "/playlists/:id", method = "get")]
    async fn get(
        &self,
        id: Path<Uuid>,
        data: Data<&PgPool>,
        auth: ApiOptionalAuthorization,
    ) -> Result<GetResponse> {
        todo!()
    }

    #[oai(path = "/playlists/:id", method = "put")]
    async fn update(
        &self,
        id: Path<Uuid>,
        playlist: Json<Playlist>,
        data: Data<&PgPool>,
        auth: ApiAuthorization,
    ) -> Result<UpdateResponse> {
        if id.0 != playlist.id {
            return Ok(UpdateResponse::Error(Json(ErrorMessage {
                error: "request path id does not match request body id".to_string(),
            })));
        }

        let api_key = auth.0.key;
        println!("api_key: {}", api_key);

        todo!()
        // Ok(Json(StatusMessage {
        //     status: "OK".to_string(),
        // }))
    }

    #[oai(path = "/playlists/:id", method = "delete")]
    async fn delete(
        &self,
        id: Path<Uuid>,
        data: Data<&PgPool>,
        auth: ApiAuthorization,
    ) -> Result<Json<StatusMessage>> {
        todo!()
    }
}
