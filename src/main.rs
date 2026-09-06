#![forbid(unsafe_code)]

use anyhow::{Context, Result};

use dotenvy::dotenv;
use poem::{EndpointExt, Route, Server, listener::TcpListener, middleware::Cors};
use poem_openapi::OpenApiService;

use sqlx::postgres::PgPoolOptions;

use playlist_thing_api::{ApiData, auth::AuthState, general, playlist};
use url::Url;

fn parse_env_var_array(value: &str) -> Vec<String> {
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

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

async fn async_main() -> Result<()> {
    dotenv().ok();

    let bind_addr = std::env::var("BIND_ADDR").unwrap_or("0.0.0.0:3000".to_string());
    let server_addr = std::env::var("SERVER_ADDR").unwrap_or("http://localhost:3000/".to_string());
    let database_url = std::env::var("DATABASE_URL").context("No DATABASE_URL provided")?;
    let oauth2_metadata_url =
        std::env::var("OAUTH2_METADATA_URL").context("No OAUTH2_METADATA_URL provided")?;
    let oauth2_audiences = std::env::var("OAUTH2_AUDIENCES").unwrap_or("".to_string());
    let cors_allowed_origins = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or("*".to_string());

    let pg_pool = PgPoolOptions::new()
        .max_connections(20)
        .min_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .idle_timeout(std::time::Duration::from_secs(300))
        .max_lifetime(std::time::Duration::from_secs(1800))
        .connect(&database_url)
        .await?;
    sqlx::migrate!().run(&pg_pool).await?;

    let http_client = reqwest::Client::new();
    let auth_state = AuthState::new(
        Url::parse(&oauth2_metadata_url).context("Invalid OAUTH2_METADATA_URL")?,
        http_client,
        parse_env_var_array(&oauth2_audiences),
    )
    .await?;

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
        Cors::new().allow_origins(parse_env_var_array(&cors_allowed_origins))
    };

    let route = Route::new()
        .nest("/", api_service)
        .nest("/swagger", ui)
        .with(cors)
        .data(ApiData {
            pg_pool: pg_pool.clone(),
            auth_state,
        });

    Server::new(TcpListener::bind(bind_addr))
        .run_with_graceful_shutdown(
            route,
            shutdown_signal(),
            Some(std::time::Duration::from_secs(10)),
        )
        .await?;

    pg_pool.close().await;

    Ok(())
}
