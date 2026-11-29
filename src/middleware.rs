//! HTTP middleware.

use poem::{
    Body, Endpoint, Middleware, Request, Result,
    error::SizedLimitError,
    web::headers::{ContentLength, HeaderMapExt},
};

/// Middleware that limits the size of request bodies.
///
/// Unlike [`poem::middleware::SizeLimit`], requests without a `Content-Length`
/// header (for example chunked transfer encoding) are not rejected with `411
/// Length Required`; their bodies are instead read up to `max_size` bytes and
/// rejected with `413 Payload Too Large` when they exceed it. This keeps
/// body-less requests such as `GET` working.
pub struct BodySizeLimit {
    max_size: usize,
}

impl BodySizeLimit {
    pub fn new(max_size: usize) -> Self {
        Self { max_size }
    }
}

impl<E: Endpoint> Middleware<E> for BodySizeLimit {
    type Output = BodySizeLimitEndpoint<E>;

    fn transform(&self, ep: E) -> Self::Output {
        BodySizeLimitEndpoint {
            inner: ep,
            max_size: self.max_size,
        }
    }
}

pub struct BodySizeLimitEndpoint<E> {
    inner: E,
    max_size: usize,
}

impl<E: Endpoint> Endpoint for BodySizeLimitEndpoint<E> {
    type Output = E::Output;

    async fn call(&self, mut req: Request) -> Result<Self::Output> {
        if let Some(content_length) = req.headers().typed_get::<ContentLength>() {
            if content_length.0 as usize > self.max_size {
                return Err(SizedLimitError::PayloadTooLarge.into());
            }
        } else {
            // Fast path for body-less requests (e.g. `GET`) that don't send
            // `Content-Length`.
            let body = req.take_body();
            if body.is_empty() {
                req.set_body(body);
            } else {
                // Without `Content-Length` the size can only be enforced while
                // reading the body.
                let body = body.into_bytes_limit(self.max_size).await?;
                req.set_body(Body::from_bytes(body));
            }
        }

        self.inner.call(req).await
    }
}
