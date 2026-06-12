use anyhow::bail;
use reqwest::Client;
use serde::Deserialize;
use url::Url;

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
    oauth2_metadata_url: Url,
    http_client: Client,
    oidc_config: OidcConfig,
}

async fn fetch_config(
    oauth2_metadata_url: &Url,
    http_client: &Client,
) -> anyhow::Result<OidcConfig> {
    let Ok(response) = http_client.get(oauth2_metadata_url.clone()).send().await else {
        bail!("Failed to fetch OAuth metadata");
    };

    let Ok(oidc_config) = response.json().await else {
        bail!("Invalid response from OAuth metadata URL");
    };

    Ok(oidc_config)
}

impl AuthState {
    pub async fn new(oauth2_metadata_url: Url, http_client: Client) -> anyhow::Result<Self> {
        let oidc_config = fetch_config(&oauth2_metadata_url, &http_client).await?;

        Ok(Self {
            oauth2_metadata_url,
            http_client,
            oidc_config,
        })
    }
}
