use poem::error::ResponseError;
use poem::http::StatusCode;
use poem::{Body, Response};

/// Central error type for API handlers.
///
/// The underlying cause is logged but never exposed to clients: only a
/// generic, human-readable message is serialized into the response body.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: &'static str,
    source: Option<sqlx::Error>,
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        let (status, message) = match &err {
            sqlx::Error::RowNotFound => (StatusCode::NOT_FOUND, "resource not found"),
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                (StatusCode::CONFLICT, "resource already exists")
            }
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "referenced resource does not exist",
            ),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "internal server error"),
        };

        if status.is_server_error() {
            tracing::error!(error = %err, "database error");
        } else {
            tracing::warn!(error = %err, "database request rejected");
        }

        Self {
            status,
            message,
            source: Some(err),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for ApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|err| err as &(dyn std::error::Error + 'static))
    }
}

impl ResponseError for ApiError {
    fn status(&self) -> StatusCode {
        self.status
    }

    fn as_response(&self) -> Response {
        let body = Body::from_json(serde_json::json!({ "error": self.message }))
            .expect("error message is always serializable");
        Response::builder()
            .status(self.status)
            .content_type("application/json; charset=utf-8")
            .body(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_not_found_maps_to_404() {
        let err = ApiError::from(sqlx::Error::RowNotFound);
        assert_eq!(err.status(), StatusCode::NOT_FOUND);
        assert_eq!(err.to_string(), "resource not found");
    }

    #[test]
    fn internal_errors_do_not_leak_the_source() {
        let err = ApiError::from(sqlx::Error::Protocol("secret detail".to_string()));
        assert_eq!(err.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(err.to_string(), "internal server error");
        assert!(!err.to_string().contains("secret detail"));
    }

    #[tokio::test]
    async fn response_body_is_generic_json() {
        let resp = ApiError::from(sqlx::Error::RowNotFound).as_response();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(resp.content_type(), Some("application/json; charset=utf-8"));
        assert_eq!(
            resp.into_body().into_string().await.unwrap(),
            r#"{"error":"resource not found"}"#
        );
    }
}
