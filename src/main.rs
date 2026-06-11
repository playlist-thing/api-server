#![forbid(unsafe_code)]

use anyhow::{Context, Result};

use dotenvy::dotenv;
use poem::{EndpointExt, Route, Server, listener::TcpListener, middleware::Cors};
use poem_openapi::OpenApiService;

use sqlx::postgres::PgPoolOptions;

use playlist_thing_api::{ApiData, general, playlist};

fn parse_cors_origins(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn main() -> Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("Failed to build tokio runtime")?
        .block_on(async_main())
}

async fn async_main() -> Result<()> {
    dotenv().ok();

    let bind_addr = std::env::var("BIND_ADDR").unwrap_or("0.0.0.0:3000".to_string());
    let server_addr = std::env::var("SERVER_ADDR").unwrap_or("http://localhost:3000/".to_string());
    let database_url = std::env::var("DATABASE_URL").context("No DATABASE_URL provided")?;
    let oauth2_metadata_url =
        std::env::var("OAUTH2_METADATA_URL").context("No OAUTH2_METADATA_URL provided")?;
    let cors_allowed_origins = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or("*".to_string());

    let pool = PgPoolOptions::new().connect(&database_url).await?;
    sqlx::migrate!().run(&pool).await?;

    let api_service = OpenApiService::new(
        (general::General, playlist::PlaylistApi),
        "playlist-thing",
        env!("CARGO_PKG_VERSION"),
    )
    .server(server_addr);
    let ui = api_service.swagger_ui();

    let cors = if cors_allowed_origins == "*" {
        Cors::new()
    } else {
        Cors::new().allow_origins(parse_cors_origins(&cors_allowed_origins))
    };

    let route = Route::new()
        .nest("/", api_service)
        .nest("/swagger", ui)
        .with(cors)
        .data(ApiData { pg_pool: pool });

    Server::new(TcpListener::bind(bind_addr)).run(route).await?;

    Ok(())
}
