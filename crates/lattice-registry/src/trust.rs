use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};

/// Ошибка проверки подписи.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TrustError {
    #[error("registry index is not signed")]
    MissingSignature,

    #[error("invalid public key: {0}")]
    InvalidKey(String),

    #[error("invalid signature encoding: {0}")]
    InvalidEncoding(String),

    #[error("signature does not match registry index")]
    Mismatch,
}

/// Источник доверия: решает, можно ли принимать документ с такой подписью.
pub trait TrustAnchor: Send + Sync {
    /// Проверить отсоединённую подпись над `payload`.
    fn verify(&self, payload: &[u8], signature: Option<&str>) -> Result<(), TrustError>;
}

/// Публичный ключ ed25519, вшитый в приложение на этапе сборки.
#[derive(Debug, Clone)]
pub struct PublicKey {
    key: VerifyingKey,
}

impl PublicKey {
    /// Разобрать ключ из base64 (32 байта).
    pub fn from_base64(raw: &str) -> Result<Self, TrustError> {
        let bytes = STANDARD
            .decode(raw.trim())
            .map_err(|err| TrustError::InvalidKey(err.to_string()))?;

        let array: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| TrustError::InvalidKey("expected 32 bytes".into()))?;

        let key = VerifyingKey::from_bytes(&array)
            .map_err(|err| TrustError::InvalidKey(err.to_string()))?;

        Ok(Self { key })
    }

    /// Ключ, соответствуюший seed из 32 байт (удобно в тестах).
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        let signing = ed25519_dalek::SigningKey::from_bytes(seed);
        Self {
            key: signing.verifying_key(),
        }
    }
}

impl TrustAnchor for PublicKey {
    fn verify(&self, payload: &[u8], signature: Option<&str>) -> Result<(), TrustError> {
        let signature = signature.ok_or(TrustError::MissingSignature)?;

        let raw = STANDARD
            .decode(signature.trim())
            .map_err(|err| TrustError::InvalidEncoding(err.to_string()))?;

        let signature = Signature::from_slice(&raw)
            .map_err(|err| TrustError::InvalidEncoding(err.to_string()))?;

        self.key
            .verify(payload, &signature)
            .map_err(|_| TrustError::Mismatch)
    }
}
