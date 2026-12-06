use std::sync::Mutex;

use berth_core::RegistryIndex;

use crate::{
    transport::{Transport, TransportError},
    trust::{TrustAnchor, TrustError},
};

/// Ошибки получения реестра.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error(transparent)]
    Transport(#[from] TransportError),

    #[error(transparent)]
    Trust(#[from] TrustError),

    #[error(transparent)]
    Schema(#[from] berth_core::Error),

    #[error("registry index is not valid utf-8")]
    NotUtf8,

    #[error("registry is not available and nothing is cached")]
    NoData,
}

#[derive(Debug, Default)]
struct Cache {
    etag: Option<String>,
    index: Option<RegistryIndex>,
    /// Сырой документ, нужен, чтобы перепроверять подпись.
    raw: Option<Vec<u8>>,
}

/// Клиент реестра: скачивает подписанный индекс, проверяет его и кэширует.
#[derive(Debug)]
pub struct RegistryClient<T, A> {
    transport: T,
    anchor: A,
    index_url: String,
    cache: Mutex<Cache>,
}

impl<T: Transport, A: TrustAnchor> RegistryClient<T, A> {
    /// Создать клиент.
    pub fn new(transport: T, anchor: A, index_url: impl Into<String>) -> Self {
        Self {
            transport,
            anchor,
            index_url: index_url.into(),
            cache: Mutex::new(Cache::default()),
        }
    }

    /// Адрес индекса.
    pub fn index_url(&self) -> &str {
        &self.index_url
    }

    /// Последний успешно проверенный индекс, если он есть.
    pub fn cached(&self) -> Option<RegistryIndex> {
        self.cache.lock().ok().and_then(|cache| cache.index.clone())
    }

    /// Обновить индекс.
    ///
    /// `Ok(None)` — индекс не изменился с прошлого раза (304), кэш актуален.
    pub fn refresh(&self) -> Result<Option<RegistryIndex>, RegistryError> {
        let etag = self.cache.lock().ok().and_then(|cache| cache.etag.clone());

        let Some(fetched) = self.transport.get(&self.index_url, etag.as_deref())? else {
            return Ok(self.cached());
        };

        // Доверие проверяется до разбора JSON: невалидный документ не должен влиять даже на ошибки.
        self.anchor
            .verify(&fetched.body, fetched.signature.as_deref())?;

        let text = std::str::from_utf8(&fetched.body).map_err(|_| RegistryError::NotUtf8)?;
        let index = RegistryIndex::from_json(text)?;

        if let Ok(mut cache) = self.cache.lock() {
            cache.etag = fetched.etag;
            cache.raw = Some(fetched.body);
            cache.index = Some(index.clone());
        }

        Ok(Some(index))
    }

    /// Индекс из кэша, а если кэша нет — ошибка. Никаких сетевых вызовов.
    pub fn require_cached(&self) -> Result<RegistryIndex, RegistryError> {
        self.cached().ok_or(RegistryError::NoData)
    }
}

#[cfg(test)]
mod tests {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use berth_core::{ProjectId, RegistryIndex};
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;
    use crate::transport::StaticTransport;

    const SEED: [u8; 32] = [7u8; 32];

    fn index_json() -> String {
        let project = serde_json::json!({
            "id": "lyrix",
            "name": "Lyrix",
            "latest": "1.4.0",
            "manifestPath": "projects/lyrix.project.json"
        });
        serde_json::json!({
            "schemaVersion": 1,
            "generatedAtMs": 1767225600000i64,
            "projects": [project]
        })
        .to_string()
    }

    fn sign(payload: &[u8]) -> String {
        let key = SigningKey::from_bytes(&SEED);
        STANDARD.encode(key.sign(payload).to_bytes())
    }

    fn client(
        body: String,
        signature: Option<String>,
    ) -> RegistryClient<StaticTransport, crate::PublicKey> {
        RegistryClient::new(
            StaticTransport::new(body, signature.as_deref()),
            crate::PublicKey::from_seed(&SEED),
            "https://registry.example/index.json",
        )
    }

    #[test]
    fn accepts_signed_index() {
        let body = index_json();
        let signature = sign(body.as_bytes());
        let client = client(body, Some(signature));

        let index = client
            .refresh()
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| {
                panic!("expected a fresh index");
            });

        assert_eq!(index.projects.len(), 1);
        assert_eq!(ProjectId::new("lyrix").unwrap().as_str(), "lyrix");
        assert_eq!(client.require_cached().unwrap().schema_version, 1);
    }

    #[test]
    fn rejects_unsigned_index() {
        let client = client(index_json(), None);
        assert!(matches!(
            client.refresh(),
            Err(RegistryError::Trust(TrustError::MissingSignature))
        ));
        assert!(client.cached().is_none());
    }

    #[test]
    fn rejects_tampered_index() {
        let body = index_json();
        let signature = sign(body.as_bytes());
        let tampered = body.replace("Lyrix", "Evilx");

        let client = client(tampered, Some(signature));
        assert!(matches!(
            client.refresh(),
            Err(RegistryError::Trust(TrustError::Mismatch))
        ));
    }

    #[test]
    fn keeps_cache_when_nothing_new() {
        let body = index_json();
        let signature = sign(body.as_bytes());
        let mut client = client(body.clone(), Some(signature));
        let _ = client.refresh();

        client.transport.response = None;
        let refreshed = client.refresh().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(refreshed, client.cached());
    }

    #[test]
    fn parses_index_type_publicly() {
        let index: RegistryIndex =
            RegistryIndex::from_json(&index_json()).unwrap_or_else(|e| panic!("{e}"));
        assert!(index.find("missing").is_none());
    }
}
