use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{Signer, Verifier};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::keys::{SigningKey, VerifyingKey};

#[derive(Debug, Error)]
pub enum TokenError {
    #[error("token has expired")]
    Expired,
    #[error("invalid token signature")]
    InvalidSignature,
    #[error("malformed token: {0}")]
    Malformed(String),
}

/// The claims embedded in a signed access token.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TokenClaims {
    /// Unique user ID.
    pub sub: String,
    /// Assigned role names.
    pub roles: Vec<String>,
    /// Token issued at.
    pub iat: DateTime<Utc>,
    /// Token expiry.
    pub exp: DateTime<Utc>,
}

impl TokenClaims {
    /// Create new token claims.
    ///
    /// `lifetime` is the global token lifetime ceiling.
    /// `max_session_durations` are per-role max session durations (if any).
    /// Effective expiry = min(lifetime, min(max_session_durations)).
    pub fn new(
        user_id: impl Into<String>,
        roles: Vec<String>,
        lifetime: Duration,
        max_session_durations: &[Duration],
    ) -> Self {
        let now = Utc::now();

        let mut effective = lifetime;
        for &d in max_session_durations {
            if d < effective {
                effective = d;
            }
        }

        TokenClaims {
            sub: user_id.into(),
            roles,
            iat: now,
            exp: now + effective,
        }
    }

    /// Check if the token has expired.
    pub fn is_expired(&self) -> bool {
        Utc::now() >= self.exp
    }
}

/// A signed access token (base64-encoded: `<claims-b64>.<signature-b64>`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessToken(pub String);

impl AccessToken {
    /// Sign claims with the given signing key, producing a token string.
    pub fn sign(claims: &TokenClaims, key: &SigningKey) -> Result<Self> {
        let claims_json = serde_json::to_vec(claims).context("failed to serialize claims")?;
        let claims_b64 = URL_SAFE_NO_PAD.encode(&claims_json);

        let signature = key.0.sign(claims_b64.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(signature.to_bytes());

        Ok(AccessToken(format!("{claims_b64}.{sig_b64}")))
    }

    /// Verify the token signature and decode the claims.
    /// Returns `TokenError` if the signature is invalid or the token is expired.
    pub fn verify(&self, key: &VerifyingKey) -> std::result::Result<TokenClaims, TokenError> {
        let (claims_b64, sig_b64) = self
            .0
            .split_once('.')
            .ok_or_else(|| TokenError::Malformed("missing '.' separator".into()))?;

        let sig_bytes = URL_SAFE_NO_PAD
            .decode(sig_b64)
            .map_err(|e| TokenError::Malformed(format!("invalid signature base64: {e}")))?;

        let signature = ed25519_dalek::Signature::from_slice(&sig_bytes)
            .map_err(|e| TokenError::Malformed(format!("invalid signature bytes: {e}")))?;

        key.0
            .verify(claims_b64.as_bytes(), &signature)
            .map_err(|_| TokenError::InvalidSignature)?;

        let claims_json = URL_SAFE_NO_PAD
            .decode(claims_b64)
            .map_err(|e| TokenError::Malformed(format!("invalid claims base64: {e}")))?;

        let claims: TokenClaims = serde_json::from_slice(&claims_json)
            .map_err(|e| TokenError::Malformed(format!("invalid claims JSON: {e}")))?;

        if claims.is_expired() {
            return Err(TokenError::Expired);
        }

        Ok(claims)
    }

    /// Return the raw token string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeyPair;

    #[test]
    fn sign_and_verify() {
        let kp = KeyPair::generate();
        let claims = TokenClaims::new("user-1", vec!["developer".into()], Duration::hours(12), &[]);

        let token = AccessToken::sign(&claims, &kp.signing).unwrap();
        let verified = token.verify(&kp.verifying).unwrap();

        assert_eq!(verified.sub, "user-1");
        assert_eq!(verified.roles, vec!["developer"]);
    }

    #[test]
    fn expired_token_rejected() {
        let kp = KeyPair::generate();
        let claims = TokenClaims {
            sub: "user-1".into(),
            roles: vec![],
            iat: Utc::now() - Duration::hours(2),
            exp: Utc::now() - Duration::hours(1),
        };

        let token = AccessToken::sign(&claims, &kp.signing).unwrap();
        let err = token.verify(&kp.verifying).unwrap_err();
        assert!(matches!(err, TokenError::Expired));
    }

    #[test]
    fn wrong_key_rejected() {
        let kp1 = KeyPair::generate();
        let kp2 = KeyPair::generate();
        let claims = TokenClaims::new("user-1", vec![], Duration::hours(12), &[]);

        let token = AccessToken::sign(&claims, &kp1.signing).unwrap();
        let err = token.verify(&kp2.verifying).unwrap_err();
        assert!(matches!(err, TokenError::InvalidSignature));
    }

    #[test]
    fn tampered_token_rejected() {
        let kp = KeyPair::generate();
        let claims = TokenClaims::new("user-1", vec![], Duration::hours(12), &[]);

        let token = AccessToken::sign(&claims, &kp.signing).unwrap();
        let tampered = AccessToken(format!("x{}", token.0));
        let err = tampered.verify(&kp.verifying).unwrap_err();
        assert!(matches!(err, TokenError::InvalidSignature | TokenError::Malformed(_)));
    }

    #[test]
    fn max_session_duration_caps_expiry() {
        let kp = KeyPair::generate();
        let claims = TokenClaims::new(
            "user-1",
            vec!["role-a".into(), "role-b".into()],
            Duration::hours(12),
            &[Duration::hours(8), Duration::hours(4)],
        );

        let token = AccessToken::sign(&claims, &kp.signing).unwrap();
        let verified = token.verify(&kp.verifying).unwrap();

        // Effective duration should be ~4 hours (the most restrictive)
        let duration = verified.exp - verified.iat;
        assert!(duration <= Duration::hours(4) + Duration::seconds(1));
        assert!(duration >= Duration::hours(4) - Duration::seconds(1));
    }
}
