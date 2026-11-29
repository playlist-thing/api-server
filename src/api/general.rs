use crate::api::ApiData;
use crate::api::responses::{ErrorMessage, StatusMessage};
use poem::Result;
use poem::web::Data;
use poem_openapi::{ApiResponse, OpenApi, payload::Json};

pub struct General;

#[derive(ApiResponse)]
enum HealthResponse {
    #[oai(status = 200)]
    Ok(Json<StatusMessage>),

    #[oai(status = 503)]
    Unavailable(Json<ErrorMessage>),
}

#[OpenApi]
impl General {
    #[oai(path = "/health", method = "get")]
    async fn health(&self, Data(data): Data<&ApiData>) -> Result<HealthResponse> {
        let db_ok = match sqlx::query("SELECT 1").execute(&data.pg_pool).await {
            Ok(_) => true,
            Err(err) => {
                tracing::error!(error = %err, "health check database query failed");
                false
            }
        };

        if db_ok {
            Ok(HealthResponse::Ok(Json(StatusMessage {
                status: "OK".to_string(),
            })))
        } else {
            Ok(HealthResponse::Unavailable(Json(ErrorMessage {
                error: "database unavailable".to_string(),
            })))
        }
    }
}
