use poem_openapi::{
    SecurityScheme, Tags,
    auth::{ApiKey, Bearer},
};

pub mod general;
pub mod playlist;
mod responses;

#[derive(Tags)]
enum ApiTags {
    Playlists,
}

#[derive(SecurityScheme)]
#[oai(
    ty = "oauth2",
    flows(authorization_code(
        authorization_url = "https://accounts.playlist-thing.com/realms/playlist-thing/protocol/openid-connect/auth",
        token_url = "https://accounts.playlist-thing.com/realms/playlist-thing/protocol/openid-connect/token"
    ))
)]
struct ApiLoginAuthorization(Bearer);

#[derive(SecurityScheme)]
#[oai(ty = "api_key", key_name = "X-API-Key", key_in = "header")]
struct ApiAuthorization(ApiKey);

#[derive(SecurityScheme)]
enum ApiOptionalAuthorization {
    ApiAuthorization(ApiAuthorization),
    #[oai(fallback)]
    NoAuth,
}
