// Adapted from https://github.com/Dunklas/tower-oauth2-resource-server, licensed under MIT
//
// MIT License
//
// Copyright (c) 2024 Rickard Andersson
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use jsonwebtoken::{
    Algorithm, DecodingKey,
    jwk::{Jwk, JwkSet, KeyAlgorithm},
};
use reqwest::Client;
use tokio::sync::Mutex;
use url::Url;

/// How long a fetched JWK set is considered fresh before it is refetched.
const JWKS_CACHE_TTL: Duration = Duration::from_secs(300);

/// Minimum delay between refresh attempts after a failed fetch, so an identity
/// provider outage does not cause one outbound request per incoming request.
const JWKS_REFRESH_BACKOFF: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct JwkData {
    pub decoding_key: DecodingKey,
    pub alg: Option<KeyAlgorithm>,
}

/// Caches the identity provider's JWK set.
///
/// The cache serves previously fetched keys when a refresh fails. This keeps
/// token verification working during short identity provider outages instead of
/// rejecting otherwise valid tokens.
#[derive(Clone)]
pub struct JwksCache {
    state: Arc<Mutex<JwksCacheState>>,
    ttl: Duration,
    refresh_backoff: Duration,
}

#[derive(Default)]
struct JwksCacheState {
    cached: Option<CachedJwks>,
    last_failure_at: Option<Instant>,
}

struct CachedJwks {
    keys: HashMap<String, JwkData>,
    fetched_at: Instant,
}

impl JwksCache {
    pub fn new() -> Self {
        Self::with_durations(JWKS_CACHE_TTL, JWKS_REFRESH_BACKOFF)
    }

    fn with_durations(ttl: Duration, refresh_backoff: Duration) -> Self {
        Self {
            state: Arc::new(Mutex::new(JwksCacheState::default())),
            ttl,
            refresh_backoff,
        }
    }

    /// Returns the JWK set, fetching it when the cache is empty or stale.
    ///
    /// If a refresh fails while a previously fetched set is cached, the stale
    /// keys are returned instead of the error. An error is only propagated when
    /// no keys have ever been fetched, in which case tokens cannot be verified
    /// at all.
    pub async fn get(
        &self,
        jwks_url: &Url,
        http_client: &Client,
    ) -> anyhow::Result<HashMap<String, JwkData>> {
        self.get_with(|| fetch_jwks(jwks_url, http_client)).await
    }

    async fn get_with<F, Fut>(&self, fetch: F) -> anyhow::Result<HashMap<String, JwkData>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = anyhow::Result<HashMap<String, JwkData>>>,
    {
        // Hold the lock across the fetch so concurrent requests share a single
        // refresh instead of all hitting the identity provider at once.
        let mut state = self.state.lock().await;

        if let Some(cached) = &state.cached
            && cached.fetched_at.elapsed() < self.ttl
        {
            return Ok(cached.keys.clone());
        }

        let backing_off = state
            .last_failure_at
            .is_some_and(|failed_at| failed_at.elapsed() < self.refresh_backoff);
        if backing_off && let Some(cached) = &state.cached {
            return Ok(cached.keys.clone());
        }

        match fetch().await {
            Ok(keys) => {
                state.cached = Some(CachedJwks {
                    keys: keys.clone(),
                    fetched_at: Instant::now(),
                });
                state.last_failure_at = None;
                Ok(keys)
            }
            Err(err) => {
                state.last_failure_at = Some(Instant::now());
                match &state.cached {
                    Some(cached) => {
                        tracing::warn!(
                            error = %err,
                            "JWKS refresh failed, using previously fetched keys"
                        );
                        Ok(cached.keys.clone())
                    }
                    None => Err(err),
                }
            }
        }
    }
}

impl Default for JwksCache {
    fn default() -> Self {
        Self::new()
    }
}

pub fn parse_jwk(jwk: &Jwk) -> anyhow::Result<(String, JwkData)> {
    let key_id = jwk.common.key_id.as_ref().context("Missing Key ID")?;
    let decoding_key = DecodingKey::from_jwk(jwk).context("Failed to decode key")?;
    let alg = jwk.common.key_algorithm;
    Ok((key_id.clone(), JwkData { decoding_key, alg }))
}

pub async fn fetch_jwks(
    jwks_url: &Url,
    http_client: &Client,
) -> anyhow::Result<HashMap<String, JwkData>> {
    let response = http_client
        .get(jwks_url.clone())
        .send()
        .await
        .context("Failed to fetch JWKS")?;
    let status = response.status();
    let response = response
        .error_for_status()
        .with_context(|| format!("JWKS endpoint returned HTTP {status}"))?;

    let jwks = response
        .json::<JwkSet>()
        .await
        .context("Invalid response from JWKS URL")?;

    jwks.keys
        .iter()
        .map(parse_jwk)
        .collect::<Result<HashMap<_, _>, _>>()
}

/// Returns the default set of allowed algorithms for JWT validation.
///
/// This includes all standard asymmetric algorithms that are considered secure.
/// HMAC algorithms (HS256, HS384, HS512) are excluded by default as they are
/// symmetric and typically not appropriate for OAuth2/OIDC flows where the
/// authorization server and resource server are separate entities.
pub fn default_allowed_algorithms() -> HashSet<Algorithm> {
    HashSet::from([
        Algorithm::RS256,
        Algorithm::RS384,
        Algorithm::RS512,
        Algorithm::ES256,
        Algorithm::ES384,
        Algorithm::PS256,
        Algorithm::PS384,
        Algorithm::PS512,
        Algorithm::EdDSA,
    ])
}

pub fn parse_jwk_alg(key_alg: &KeyAlgorithm) -> Option<Algorithm> {
    match key_alg {
        KeyAlgorithm::RS256 => Some(Algorithm::RS256),
        KeyAlgorithm::RS384 => Some(Algorithm::RS384),
        KeyAlgorithm::RS512 => Some(Algorithm::RS512),
        KeyAlgorithm::PS256 => Some(Algorithm::PS256),
        KeyAlgorithm::PS384 => Some(Algorithm::PS384),
        KeyAlgorithm::PS512 => Some(Algorithm::PS512),
        KeyAlgorithm::ES256 => Some(Algorithm::ES256),
        KeyAlgorithm::ES384 => Some(Algorithm::ES384),
        KeyAlgorithm::EdDSA => Some(Algorithm::EdDSA),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn jwk_data() -> JwkData {
        JwkData {
            decoding_key: DecodingKey::from_secret(b"test-secret"),
            alg: None,
        }
    }

    fn keys() -> HashMap<String, JwkData> {
        HashMap::from([("key-id".to_string(), jwk_data())])
    }

    #[tokio::test]
    async fn serves_cached_keys_while_fresh() {
        let cache = JwksCache::with_durations(Duration::from_secs(60), Duration::from_secs(60));
        let calls = AtomicUsize::new(0);
        let fetch = || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(keys())
        };

        cache.get_with(fetch).await.unwrap();
        cache.get_with(fetch).await.unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn refetches_after_the_ttl_expires() {
        let cache = JwksCache::with_durations(Duration::ZERO, Duration::ZERO);
        let calls = AtomicUsize::new(0);
        let fetch = || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(keys())
        };

        cache.get_with(fetch).await.unwrap();
        cache.get_with(fetch).await.unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn falls_back_to_cached_keys_when_a_refresh_fails() {
        let cache = JwksCache::with_durations(Duration::ZERO, Duration::ZERO);
        let calls = AtomicUsize::new(0);
        let fetch = || async {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Ok(keys())
            } else {
                Err(anyhow::anyhow!("identity provider is down"))
            }
        };

        let first = cache.get_with(fetch).await.unwrap();
        let second = cache.get_with(fetch).await.unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(second.len(), first.len());
    }

    #[tokio::test]
    async fn propagates_refresh_errors_when_nothing_is_cached() {
        let cache = JwksCache::with_durations(Duration::ZERO, Duration::ZERO);
        let result = cache
            .get_with(|| async { Err(anyhow::anyhow!("identity provider is down")) })
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn does_not_retry_during_the_backoff_window() {
        let cache = JwksCache::with_durations(Duration::ZERO, Duration::from_secs(60));
        let calls = AtomicUsize::new(0);
        let fetch = || async {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Ok(keys())
            } else {
                Err(anyhow::anyhow!("identity provider is down"))
            }
        };

        cache.get_with(fetch).await.unwrap();
        // First stale read attempts a refresh and fails, returning the cached keys.
        cache.get_with(fetch).await.unwrap();
        // The next read is still within the backoff window and must not retry.
        cache.get_with(fetch).await.unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
