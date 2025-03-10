use poem_openapi::Object;

#[derive(Object)]
pub struct StatusMessage {
    pub status: String,
}

#[derive(Object)]
pub struct ErrorMessage {
    pub error: String,
}
