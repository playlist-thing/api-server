use crate::api::responses::StatusMessage;
use poem_openapi::{OpenApi, payload::Json};

pub struct General;

#[OpenApi]
impl General {
    #[oai(path = "/health", method = "get")]
    async fn health(&self) -> Json<StatusMessage> {
        Json(StatusMessage {
            status: "OK".to_string(),
        })
    }
}
