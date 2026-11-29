use std::collections::HashSet;

use anyhow::{Context, anyhow, bail};
use jsonwebtoken::{Algorithm, decode, decode_header};
use poem_openapi::auth::Bearer;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_with::{OneOrMany, formats::PreferMany, serde_as};
use url::Url;
use uuid::Uuid;

use crate::auth::{
    jwk::{default_allowed_algorithms, fetch_jwks, parse_jwk_alg},
    validation::{ClaimsValidationSpec, create_validation},
};

mod jwk;
mod validation;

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

#[derive(Clone, Debug, Deserialize)]
pub struct OidcConfig {
    pub jwks_uri: Url,
    pub issuer: String,
    pub claims_supported: Option<Vec<String>>,
}

#[derive(Clone)]
pub struct AuthState {
    oidc_config: OidcConfig,
    allowed_algorithms: HashSet<Algorithm>,
    claims_validation_spec: ClaimsValidationSpec,

    http_client: Client,
}

#[serde_as]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Claims {
    pub iss: Option<String>,
    pub sub: Option<String>,
    #[serde_as(as = "OneOrMany<_, PreferMany>")]
    #[serde(default)]
    pub aud: Vec<String>,
    pub jti: Option<String>,
}

impl Claims {
    /// The `sub` claim parsed as a UUID.
    ///
    /// Account ids are UUIDs, so a `sub` that is missing or not a UUID cannot identify an
    /// account. Callers should treat `None` as "not authorized".
    pub fn subject_uuid(&self) -> Option<Uuid> {
        self.sub
            .as_deref()
            .and_then(|sub| Uuid::parse_str(sub).ok())
    }
}

async fn fetch_config(
    oauth2_metadata_url: &Url,
    http_client: &Client,
) -> anyhow::Result<OidcConfig> {
    let response = http_client
        .get(oauth2_metadata_url.clone())
        .send()
        .await
        .context("Failed to fetch OAuth metadata")?;
    let status = response.status();
    let response = response
        .error_for_status()
        .with_context(|| format!("OAuth2 metadata endpoint returned HTTP {status}"))?;

    let oidc_config = response
        .json()
        .await
        .context("Invalid response from OAuth metadata URL")?;

    Ok(oidc_config)
}

impl AuthState {
    pub async fn new(
        oauth2_metadata_url: Url,
        http_client: Client,
        audiences: Vec<String>,
    ) -> anyhow::Result<Self> {
        let oidc_config = fetch_config(&oauth2_metadata_url, &http_client).await?;
        let _jwks = fetch_jwks(&oidc_config.jwks_uri, &http_client).await?;

        let allowed_algorithms = default_allowed_algorithms();

        let claims_validation_spec =
            ClaimsValidationSpec::recommended_claims_spec(&audiences, &oidc_config);

        Ok(Self {
            oidc_config,
            allowed_algorithms,
            claims_validation_spec,

            http_client,
        })
    }

    pub async fn authorize(&self, bearer: Bearer) -> anyhow::Result<Claims> {
        let token = bearer.token;

        let header = decode_header(token.as_str()).context("Error parsing JWT")?;
        let key_id = header.kid.ok_or(anyhow!("Error parsing JWT"))?;

        let jwks = fetch_jwks(&self.oidc_config.jwks_uri, &self.http_client).await?;

        let jwk_info = jwks.get(&key_id).context("Invalid Key ID")?;

        let jwk_alg = match jwk_info.alg {
            Some(jwk_alg) => {
                if let Some(jwk_alg) = parse_jwk_alg(&jwk_alg) {
                    Some(jwk_alg)
                } else {
                    bail!("Invalid JWK algorithm {}", jwk_alg);
                }
            }
            None => None,
        };

        if let Some(jwk_alg) = jwk_alg
            && jwk_alg != header.alg
        {
            bail!(
                "Header algorithm {:?} mismatched with JWK algorithm {:?}",
                header.alg,
                jwk_alg
            );
        }

        let validation_alg = jwk_alg.unwrap_or(header.alg);

        if !self.allowed_algorithms.contains(&validation_alg) {
            bail!("Algorithm {:?} is not supported", validation_alg);
        }

        let validation = create_validation(&validation_alg, &self.claims_validation_spec);

        match decode(token.as_str(), &jwk_info.decoding_key, &validation) {
            Ok(result) => Ok(result.claims),
            Err(e) => bail!("validation failed due to {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims_with_sub(sub: Option<&str>) -> Claims {
        Claims {
            iss: None,
            sub: sub.map(str::to_owned),
            aud: Vec::new(),
            jti: None,
        }
    }

    #[test]
    fn subject_uuid_parses_valid_uuid() {
        let uuid = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        let claims = claims_with_sub(Some(&uuid.to_string()));
        assert_eq!(claims.subject_uuid(), Some(uuid));
    }

    #[test]
    fn subject_uuid_rejects_invalid_uuid() {
        for sub in ["", "not-a-uuid", "0123456789abcdef"] {
            let claims = claims_with_sub(Some(sub));
            assert_eq!(claims.subject_uuid(), None, "expected None for {sub:?}");
        }
    }

    #[test]
    fn subject_uuid_rejects_missing_sub() {
        assert_eq!(claims_with_sub(None).subject_uuid(), None);
    }
}
