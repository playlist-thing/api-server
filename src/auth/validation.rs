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

use jsonwebtoken::{Algorithm, Validation};

use crate::auth::OidcConfig;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClaimsValidationSpec {
    pub iss: Option<String>,
    pub exp: bool,
    pub nbf: bool,
    pub aud: Vec<String>,
}

impl ClaimsValidationSpec {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn recommended_claims_spec(
        audiences: &Vec<String>,
        oidc_config: &OidcConfig,
    ) -> ClaimsValidationSpec {
        let mut claims_spec = ClaimsValidationSpec::new().exp(true).aud(audiences);

        if let Some(claims_supported) = &oidc_config.claims_supported
            && claims_supported.contains(&"nbf".to_owned())
        {
            claims_spec = claims_spec.nbf(true);
        }

        claims_spec = claims_spec.iss(oidc_config.issuer.as_str());

        claims_spec
    }

    pub fn iss(mut self, issuer: &str) -> Self {
        self.iss = Some(issuer.to_owned());
        self
    }

    pub fn exp(mut self, validate: bool) -> Self {
        self.exp = validate;
        self
    }

    pub fn nbf(mut self, validate: bool) -> Self {
        self.nbf = validate;
        self
    }

    pub fn aud(mut self, audiences: &Vec<String>) -> Self {
        self.aud = audiences.to_owned();
        self
    }
}

pub fn create_validation(alg: &Algorithm, claims_validation: &ClaimsValidationSpec) -> Validation {
    let mut validation = Validation::new(*alg);
    let mut required_claims = Vec::<&'static str>::new();
    if let Some(iss) = &claims_validation.iss {
        required_claims.push("iss");
        validation.set_issuer(&[iss]);
    }
    if claims_validation.exp {
        required_claims.push("exp");
        validation.validate_exp = true;
    }
    if claims_validation.nbf {
        required_claims.push("nbf");
        validation.validate_nbf = true;
    }
    // Audience validation is always enforced. An empty audience list is rejected
    // at startup in main.rs, so this branch must never disable validation.
    debug_assert!(
        !claims_validation.aud.is_empty(),
        "audiences must be non-empty; startup rejects empty OAUTH2_AUDIENCES"
    );
    required_claims.push("aud");
    validation.set_audience(&claims_validation.aud);
    required_claims.push("sub");
    validation.set_required_spec_claims(&required_claims);
    validation
}
