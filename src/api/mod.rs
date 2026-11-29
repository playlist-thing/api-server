use poem_openapi::{SecurityScheme, Tags, auth::Bearer};
use sqlx::PgPool;

use crate::auth::AuthState;

mod error;
pub mod general;
pub mod playlist;
mod responses;

#[derive(Tags)]
enum ApiTags {
    Playlists,
}

// TODO don't hardcode the URLs, instead discover them based on OpenID configuration metadata
#[derive(SecurityScheme)]
#[oai(
    ty = "oauth2",
    flows(authorization_code(
        authorization_url = "https://accounts.playlist-thing.com/realms/playlist-thing/protocol/openid-connect/auth",
        token_url = "https://accounts.playlist-thing.com/realms/playlist-thing/protocol/openid-connect/token"
    ))
)]
struct ApiAuthorization(Bearer);

#[derive(SecurityScheme)]
enum ApiOptionalAuthorization {
    ApiAuthorization(ApiAuthorization),
    #[oai(fallback)]
    NoAuth,
}

#[derive(Clone)]
pub struct ApiData {
    pub pg_pool: PgPool,
    pub auth_state: AuthState,
}
