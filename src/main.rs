use poem::{EndpointExt, Route, Server, listener::TcpListener, middleware::Cors};
use poem_openapi::OpenApiService;

use playlist_thing_api::general;
use playlist_thing_api::playlist;

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    let bind_addr = std::env::var("BIND_ADDR").unwrap_or("0.0.0.0:3000".to_string());
    let server_addr = std::env::var("SERVER_ADDR").unwrap_or("http://localhost:3000/".to_string());

    let api_service = OpenApiService::new(
        (general::General, playlist::PlaylistApi),
        "playlist-thing",
        env!("CARGO_PKG_VERSION"),
    )
    .server(server_addr);
    let ui = api_service.swagger_ui();

    let route = Route::new()
        .nest("/", api_service)
        .nest("/swagger", ui)
        .with(Cors::new());

    Server::new(TcpListener::bind(bind_addr)).run(route).await
}
