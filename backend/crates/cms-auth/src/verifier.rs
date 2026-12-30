use async_trait::async_trait;
use cms_core::{Actor, CoreError, CoreResult, ExternalUserId, Permission};
use jsonwebtoken::{DecodingKey, Validation, decode};
use serde_json::{Map, Value};

use crate::{ClaimMapping, JwtAlgorithm, JwtConfig, JwtKeyMaterial, has_admin_role};

/// Seam for verifying bearer tokens issued by the host application.
#[async_trait]
pub trait TokenVerifier: Send + Sync {
    async fn verify(&self, token: &str) -> CoreResult<Actor>;
}

/// Production JWT verifier supporting symmetric (HS*) and asymmetric (RS256/ES256)
/// host tokens with configurable claim mapping.
pub struct JwtTokenVerifier {
    decoding_key: DecodingKey,
    validation: Validation,
    claims: ClaimMapping,
}

impl JwtTokenVerifier {
    pub fn new(config: JwtConfig) -> CoreResult<Self> {
        let decoding_key = build_decoding_key(config.algorithm, &config.key)?;

        let mut validation = Validation::new(config.algorithm.to_jsonwebtoken());
        validation.leeway = config.leeway_secs;
        validation.validate_exp = true;

        match &config.audience {
            Some(aud) if !aud.trim().is_empty() => {
                validation.validate_aud = true;
                validation.set_audience(&[aud.trim()]);
            }
            _ => {
                validation.validate_aud = false;
            }
        }

        if let Some(iss) = &config.issuer
            && !iss.trim().is_empty()
        {
            validation.set_issuer(&[iss.trim()]);
        }

        Ok(Self {
            decoding_key,
            validation,
            claims: config.claims,
        })
    }

    fn map_claims(&self, payload: &Map<String, Value>) -> CoreResult<Actor> {
        let raw_user_id = payload
            .get(&self.claims.user_id_claim)
            .and_then(value_to_id_string)
            .ok_or_else(|| {
                CoreError::Unauthorized(format!(
                    "JWT missing required identity claim '{}'",
                    self.claims.user_id_claim
                ))
            })?;

        let user_id = ExternalUserId::new(raw_user_id)
            .map_err(|_| CoreError::Unauthorized("JWT identity claim is empty".into()))?;

        let roles = extract_roles(payload, &self.claims.roles_claim);
        let raw_permissions = extract_string_list(payload.get(&self.claims.permissions_claim));

        let is_admin_by_flag = self
            .claims
            .is_admin_claim
            .as_deref()
            .and_then(|key| payload.get(key))
            .is_some_and(value_is_truthy);
        let is_admin_by_role = has_admin_role(&roles, &self.claims.admin_roles);
        let is_admin_by_permission =
            has_admin_role(&raw_permissions, &self.claims.admin_permissions);
        let is_admin = is_admin_by_flag || is_admin_by_role || is_admin_by_permission;

        let mut permissions = Vec::new();
        for raw_perm in raw_permissions {
            if let Some(perm) = Permission::from_claim_str(&raw_perm)
                && !permissions.contains(&perm)
            {
                permissions.push(perm);
            }
        }

        let display_name = self
            .claims
            .display_name_claim
            .as_deref()
            .and_then(|key| payload.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let email = self
            .claims
            .email_claim
            .as_deref()
            .and_then(|key| payload.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        Ok(Actor {
            user_id,
            roles,
            permissions,
            is_admin,
            display_name,
            email,
        })
    }
}

#[async_trait]
impl TokenVerifier for JwtTokenVerifier {
    async fn verify(&self, token: &str) -> CoreResult<Actor> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err(CoreError::Unauthorized("missing JWT token".into()));
        }

        let token_data =
            decode::<Map<String, Value>>(trimmed, &self.decoding_key, &self.validation)
                .map_err(|err| CoreError::Unauthorized(format!("invalid JWT: {err}")))?;

        self.map_claims(&token_data.claims)
    }
}

fn build_decoding_key(algorithm: JwtAlgorithm, key: &JwtKeyMaterial) -> CoreResult<DecodingKey> {
    match (algorithm, key) {
        (alg, JwtKeyMaterial::HmacSecret(secret)) if alg.is_symmetric() => {
            if secret.trim().is_empty() {
                return Err(CoreError::Validation(
                    "JWT HMAC secret must not be empty".into(),
                ));
            }
            Ok(DecodingKey::from_secret(secret.as_bytes()))
        }
        (JwtAlgorithm::Rs256, JwtKeyMaterial::PublicKeyPem(pem)) => {
            DecodingKey::from_rsa_pem(pem.as_bytes())
                .map_err(|err| CoreError::Validation(format!("invalid RSA public key PEM: {err}")))
        }
        (JwtAlgorithm::Es256, JwtKeyMaterial::PublicKeyPem(pem)) => {
            DecodingKey::from_ec_pem(pem.as_bytes())
                .map_err(|err| CoreError::Validation(format!("invalid EC public key PEM: {err}")))
        }
        _ => Err(CoreError::Validation(
            "JWT key material does not match configured algorithm".into(),
        )),
    }
}

fn value_is_truthy(val: &Value) -> bool {
    match val {
        Value::Bool(flag) => *flag,
        Value::Number(num) => num.as_u64() == Some(1),
        Value::String(s) => matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "1"),
        _ => false,
    }
}

fn value_to_id_string(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn extract_roles(payload: &Map<String, Value>, configured_key: &str) -> Vec<String> {
    let primary = extract_string_list(payload.get(configured_key));
    if !primary.is_empty() {
        return primary;
    }

    // Common host fallback: singular `role` claim when `roles` is configured.
    if configured_key == "roles" {
        return extract_string_list(payload.get("role"));
    }

    Vec::new()
}

fn extract_string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        Some(Value::String(single)) => single
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_utils::{exp_in_future, sign_hs256};

    #[tokio::test]
    async fn verifies_hs256_admin_token_with_numeric_subject() {
        let verifier = JwtTokenVerifier::new(JwtConfig::hs256("super-secret")).unwrap();
        let token = sign_hs256(
            "super-secret",
            &json!({
                "sub": 42,
                "role": "admin",
                "name": "Sara",
                "exp": exp_in_future(3600),
            }),
        );

        let actor = verifier.verify(&token).await.unwrap();
        assert_eq!(actor.user_id.as_str(), "42");
        assert!(actor.is_admin);
        assert_eq!(actor.display_name.as_deref(), Some("Sara"));
        assert!(actor.can(Permission::PostCreate));
    }

    #[tokio::test]
    async fn verifies_scoped_permissions_for_non_admin_editor() {
        let verifier = JwtTokenVerifier::new(JwtConfig::hs256("super-secret")).unwrap();
        let token = sign_hs256(
            "super-secret",
            &json!({
                "sub": "user-7",
                "roles": ["member"],
                "permissions": ["cms:posts:create", "posts:edit_own"],
                "exp": exp_in_future(3600),
            }),
        );

        let actor = verifier.verify(&token).await.unwrap();
        assert!(!actor.is_admin);
        assert!(actor.can(Permission::PostCreate));
        assert!(actor.can(Permission::PostEditOwn));
        assert!(!actor.can(Permission::PostDeleteAny));
    }

    #[tokio::test]
    async fn rejects_expired_or_tampered_tokens() {
        let verifier = JwtTokenVerifier::new(JwtConfig::hs256("super-secret")).unwrap();
        let wrong_secret_token = sign_hs256(
            "wrong-secret",
            &json!({
                "sub": "user-1",
                "exp": exp_in_future(3600),
            }),
        );
        assert!(verifier.verify(&wrong_secret_token).await.is_err());

        let expired_token = sign_hs256(
            "super-secret",
            &json!({
                "sub": "user-1",
                "exp": 1,
            }),
        );
        assert!(verifier.verify(&expired_token).await.is_err());
    }

    #[tokio::test]
    async fn recognizes_admin_via_is_admin_claim_without_admin_role() {
        let verifier = JwtTokenVerifier::new(JwtConfig::hs256("super-secret")).unwrap();
        let token = sign_hs256(
            "super-secret",
            &json!({
                "sub": "user-99",
                "roles": ["member"],
                "is_admin": true,
                "exp": exp_in_future(3600),
            }),
        );

        let actor = verifier.verify(&token).await.unwrap();
        assert!(actor.is_admin);
        assert!(actor.has_admin_surface_access());
    }

    #[tokio::test]
    async fn recognizes_admin_via_coarse_admin_permission_claim() {
        let verifier = JwtTokenVerifier::new(JwtConfig::hs256("super-secret")).unwrap();
        let token = sign_hs256(
            "super-secret",
            &json!({
                "sub": "user-100",
                "roles": ["member"],
                "permissions": ["cms:admin"],
                "exp": exp_in_future(3600),
            }),
        );

        let actor = verifier.verify(&token).await.unwrap();
        assert!(actor.is_admin);
        assert!(actor.can(Permission::PostDeleteAny));
    }
}
