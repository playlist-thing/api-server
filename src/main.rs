use poem::{Route, Server, listener::TcpListener};
use poem_openapi::{Object, OpenApi, OpenApiService, payload::Json};

#[derive(Object)]
struct HealthResponse {
    status: String,
}

struct Api;

#[OpenApi]
impl Api {
    #[oai(path = "/health", method = "get")]
    async fn health(&self) -> Json<HealthResponse> {
        Json(HealthResponse {
            status: "OK".to_string(),
        })
    }
}

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    let bind_addr = std::env::var("BIND_ADDR").unwrap_or("0.0.0.0:3000".to_string());
    let server_addr = std::env::var("SERVER_ADDR").unwrap_or("http://localhost:3000/".to_string());

    let api_service =
        OpenApiService::new(Api, "playlist-thing", env!("CARGO_PKG_VERSION")).server(server_addr);
    let ui = api_service.swagger_ui();

    Server::new(TcpListener::bind(bind_addr))
        .run(Route::new().nest("/", api_service).nest("/swagger", ui))
        .await
}
