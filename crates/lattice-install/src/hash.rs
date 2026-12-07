use std::fmt::Write as _;

use lattice_core::Artifact;
use sha2::{Digest, Sha256};

/// Потоковый SHA-256: хэшируем по мере скачивания, не держа файл в памяти.
#[derive(Debug, Clone)]
pub struct Sha256Hasher {
    inner: Sha256,
    written: u64,
}

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256Hasher {
    /// Новый пустой хэшер.
    pub fn new() -> Self {
        Self {
            inner: Sha256::new(),
            written: 0,
        }
    }

    /// Добавить кусок данных.
    pub fn update(&mut self, chunk: &[u8]) {
        self.inner.update(chunk);
        self.written += chunk.len() as u64;
    }

    /// Сколько байт уже прошло через хэшер.
    pub const fn written(&self) -> u64 {
        self.written
    }

    /// Завершить и вернуть hex-строку в нижнем регистре.
    pub fn finish_hex(self) -> String {
        let digest = self.inner.finalize();
        let mut out = String::with_capacity(64);
        for byte in digest {
            // Запись в String не может провалиться.
            let _ = write!(&mut out, "{byte:02x}");
        }
        out
    }
}

/// Ошибка проверки артефакта.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VerifyError {
    #[error("size mismatch: expected {expected} bytes, got {actual}")]
    SizeMismatch { expected: u64, actual: u64 },

    #[error("sha256 mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
}

/// Проверить размер и SHA-256 скачанных байтов против объявленных в манифесте.
pub fn verify_bytes(bytes: &[u8], artifact: &Artifact) -> Result<(), VerifyError> {
    let actual_size = bytes.len() as u64;
    if actual_size != artifact.size_bytes {
        return Err(VerifyError::SizeMismatch {
            expected: artifact.size_bytes,
            actual: actual_size,
        });
    }

    let mut hasher = Sha256Hasher::new();
    hasher.update(bytes);
    let actual = hasher.finish_hex();

    if !actual.eq_ignore_ascii_case(&artifact.sha256) {
        return Err(VerifyError::HashMismatch {
            expected: artifact.sha256.to_lowercase(),
            actual,
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_known_input() {
        let mut hasher = Sha256Hasher::new();
        hasher.update(b"abc");
        assert_eq!(hasher.written(), 3);
        assert_eq!(
            hasher.finish_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hashing_is_incremental() {
        let full = {
            let mut hasher = Sha256Hasher::new();
            hasher.update(b"hello world");
            hasher.finish_hex()
        };

        let split = {
            let mut hasher = Sha256Hasher::new();
            hasher.update(b"hello ");
            hasher.update(b"world");
            hasher.finish_hex()
        };

        assert_eq!(full, split);
    }
}
