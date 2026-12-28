#![forbid(unsafe_code)]

use std::io::IsTerminal;
use std::time::Duration;

use anyhow::{Context, Result};

use dotenvy::dotenv;
use poem::{
    EndpointExt, Route, Server,
    listener::TcpListener,
    middleware::{Cors, Tracing},
};
use poem_openapi::OpenApiService;

use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

use playlist_thing_api::{
    ApiData, auth::AuthState, general, middleware::BodySizeLimit, playlist,
    schema::limits::MAX_REQUEST_BODY_SIZE,
};
use url::Url;

/// Upper bound for establishing a connection to the identity provider.
const OIDC_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Upper bound for a complete identity provider request (metadata or JWKS).
const OIDC_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

fn parse_env_var_array(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Initializes logging. Verbosity is controlled with `RUST_LOG` (defaults to `info`).
fn init_tracing() {
    let filter = match std::env::var("RUST_LOG") {
        Ok(_) => EnvFilter::try_from_default_env().unwrap_or_else(|err| {
            eprintln!("invalid RUST_LOG value, falling back to \"info\": {err}");
            EnvFilter::new("info")
        }),
        Err(_) => EnvFilter::new("info"),
    };

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        // Colors are unreadable in log aggregators, keep them for interactive use only.
        .with_ansi(std::io::stdout().is_terminal())
        .init();
}

fn main() -> Result<()> {
    init_tracing();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("Failed to build tokio runtime")?;

    match runtime.block_on(async_main()) {
        Ok(()) => Ok(()),
        Err(err) => {
            tracing::error!("fatal error: {err:#}");
            std::process::exit(1);
        }
    }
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
        _ = ctrl_c => tracing::info!("received SIGINT, shutting down"),
        _ = terminate => tracing::info!("received SIGTERM, shutting down"),
    }
}

async fn async_main() -> Result<()> {
    dotenv().ok();

    let bind_addr = std::env::var("BIND_ADDR").unwrap_or("0.0.0.0:3000".to_string());
    let server_addr =
        std::env::var("SERVER_ADDR").unwrap_or("http://localhost:3000/api/".to_string());
    let database_url = std::env::var("DATABASE_URL").context("No DATABASE_URL provided")?;
    let oauth2_metadata_url =
        std::env::var("OAUTH2_METADATA_URL").context("No OAUTH2_METADATA_URL provided")?;
    let oauth2_audiences = parse_env_var_array(
        &std::env::var("OAUTH2_AUDIENCES").context("No OAUTH2_AUDIENCES provided")?,
    );
    if oauth2_audiences.is_empty() {
        anyhow::bail!("OAUTH2_AUDIENCES must contain at least one audience");
    }
    let cors_allowed_origins = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or("*".to_string());

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        bind_addr = %bind_addr,
        server_addr = %server_addr,
        "starting playlist-thing-api"
    );

    let pg_pool = PgPoolOptions::new()
        .max_connections(20)
        .min_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .idle_timeout(std::time::Duration::from_secs(300))
        .max_lifetime(std::time::Duration::from_secs(1800))
        .connect(&database_url)
        .await
        .context("Failed to connect to the database")?;
    tracing::info!(
        max_connections = pg_pool.options().get_max_connections(),
        "database connection pool ready"
    );

    sqlx::migrate!()
        .run(&pg_pool)
        .await
        .context("Failed to run database migrations")?;
    tracing::info!("database migrations applied");

    // Without timeouts a stalled identity provider would hang every request
    // that needs to verify a token.
    let http_client = reqwest::Client::builder()
        .connect_timeout(OIDC_CONNECT_TIMEOUT)
        .timeout(OIDC_REQUEST_TIMEOUT)
        .build()
        .context("Failed to build the HTTP client")?;
    let auth_state = AuthState::new(
        Url::parse(&oauth2_metadata_url).context("Invalid OAUTH2_METADATA_URL")?,
        http_client,
        oauth2_audiences.clone(),
    )
    .await
    .context("Failed to initialize authentication state")?;

    tracing::info!(
        metadata_url = %oauth2_metadata_url,
        audiences = ?oauth2_audiences,
        "OIDC authentication initialized"
    );

    let api_service = OpenApiService::new(
        (general::General, playlist::PlaylistApi),
        "playlist-thing",
        env!("CARGO_PKG_VERSION"),
    )
    .server(server_addr);
    let ui = api_service.swagger_ui();
    let spec = api_service.spec_endpoint();

    let cors = if cors_allowed_origins == "*" {
        tracing::warn!("CORS_ALLOWED_ORIGINS is \"*\": any origin may call this API");
        Cors::new()
    } else {
        tracing::info!(allowed_origins = %cors_allowed_origins, "CORS origins configured");
        Cors::new().allow_origins(parse_env_var_array(&cors_allowed_origins))
    };

    let route = Route::new()
        .nest("/api", api_service)
        .nest("/swagger", ui)
        .at("/openapi.json", spec)
        .with(BodySizeLimit::new(MAX_REQUEST_BODY_SIZE))
        .with(cors)
        .with(Tracing)
        .data(ApiData {
            pg_pool: pg_pool.clone(),
            auth_state,
        });

    tracing::info!(addr = %bind_addr, "starting http server");
    Server::new(TcpListener::bind(bind_addr))
        .run_with_graceful_shutdown(
            route,
            shutdown_signal(),
            Some(std::time::Duration::from_secs(10)),
        )
        .await
        .context("Failed to run the http server")?;
    tracing::info!("http server stopped, closing database pool");

    pg_pool.close().await;
    tracing::info!("shutdown complete");

    Ok(())
}
