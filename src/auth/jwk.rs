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

use anyhow::Context;
use cached::cached;
use jsonwebtoken::{
    Algorithm, DecodingKey,
    jwk::{Jwk, JwkSet, KeyAlgorithm},
};
use reqwest::Client;
use url::Url;

#[derive(Clone)]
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

#[cached(
    ttl_secs = 60,
    key = "String",
    convert = r#"{ jwks_url.to_string() }"#,
    sync_writes = "by_key"
)]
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
