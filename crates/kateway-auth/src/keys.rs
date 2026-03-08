use std::path::Path;

use anyhow::{Context, Result};
use ed25519_dalek::{
    SigningKey as DalekSigningKey, VerifyingKey as DalekVerifyingKey,
    pkcs8::{DecodePrivateKey, EncodePrivateKey, spki::DecodePublicKey},
};
use rand::rngs::OsRng;

/// Ed25519 signing key (private). Held by the control plane.
#[derive(Debug)]
pub struct SigningKey(pub(crate) DalekSigningKey);

/// Ed25519 verifying key (public). Distributed to proxies.
#[derive(Debug, Clone)]
pub struct VerifyingKey(pub(crate) DalekVerifyingKey);

/// A key pair containing both signing and verifying keys.
pub struct KeyPair {
    pub signing: SigningKey,
    pub verifying: VerifyingKey,
}

impl KeyPair {
    /// Generate a new random Ed25519 key pair.
    pub fn generate() -> Self {
        let signing = DalekSigningKey::generate(&mut OsRng);
        let verifying = signing.verifying_key();
        KeyPair {
            signing: SigningKey(signing),
            verifying: VerifyingKey(verifying),
        }
    }
}

impl SigningKey {
    /// Load a signing key from a PEM file.
    pub fn from_pem_file(path: &Path) -> Result<Self> {
        let pem = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read signing key from {}", path.display()))?;
        let key = DalekSigningKey::from_pkcs8_pem(&pem)
            .with_context(|| "failed to parse Ed25519 private key PEM")?;
        Ok(SigningKey(key))
    }

    /// Serialize the signing key to PEM format.
    pub fn to_pem(&self) -> Result<String> {
        let pem = self
            .0
            .to_pkcs8_pem(ed25519_dalek::pkcs8::spki::der::pem::LineEnding::LF)
            .with_context(|| "failed to encode signing key as PEM")?;
        Ok(pem.to_string())
    }

    /// Save the signing key to a PEM file.
    pub fn save_pem(&self, path: &Path) -> Result<()> {
        let pem = self.to_pem()?;
        std::fs::write(path, pem)
            .with_context(|| format!("failed to write signing key to {}", path.display()))?;
        Ok(())
    }

    /// Get the corresponding verifying (public) key.
    pub fn verifying_key(&self) -> VerifyingKey {
        VerifyingKey(self.0.verifying_key())
    }
}

impl VerifyingKey {
    /// Load a verifying key from raw bytes (32 bytes).
    pub fn from_bytes(bytes: &[u8; 32]) -> Result<Self> {
        let key = DalekVerifyingKey::from_bytes(bytes)
            .with_context(|| "invalid Ed25519 public key bytes")?;
        Ok(VerifyingKey(key))
    }

    /// Serialize the verifying key to raw bytes (32 bytes).
    pub fn to_bytes(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    /// Load a verifying key from a PEM file.
    pub fn from_pem_file(path: &Path) -> Result<Self> {
        let pem = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read verifying key from {}", path.display()))?;
        let key = DalekVerifyingKey::from_public_key_pem(&pem)
            .with_context(|| "failed to parse Ed25519 public key PEM")?;
        Ok(VerifyingKey(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_key_pair() {
        let kp = KeyPair::generate();
        let pub_bytes = kp.verifying.to_bytes();
        let restored = VerifyingKey::from_bytes(&pub_bytes).unwrap();
        assert_eq!(restored.to_bytes(), pub_bytes);
    }

    #[test]
    fn roundtrip_signing_key_pem() {
        let kp = KeyPair::generate();
        let pem = kp.signing.to_pem().unwrap();
        assert!(pem.contains("PRIVATE KEY"));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.pem");
        kp.signing.save_pem(&path).unwrap();

        let loaded = SigningKey::from_pem_file(&path).unwrap();
        assert_eq!(loaded.0.to_bytes(), kp.signing.0.to_bytes());
    }
}
