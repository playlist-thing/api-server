use std::collections::{HashMap, HashSet};

use anyhow::Context;
use jsonwebtoken::{
    Algorithm, DecodingKey,
    jwk::{Jwk, JwkSet, KeyAlgorithm},
};
use reqwest::Client;
use url::Url;

pub struct JwkData {
    pub decoding_key: DecodingKey,
    pub alg: Option<KeyAlgorithm>,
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
        .map(|jwk| parse_jwk(jwk))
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
