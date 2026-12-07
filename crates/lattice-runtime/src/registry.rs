//! Источник каталога: локальная папка реестра или HTTPS-хостинг, плюс проверка подписи.

use std::{
    fs,
    path::{Path, PathBuf},
};

use lattice_core::{ProjectManifest, RegistryIndex};
use lattice_registry::{PublicKey, TrustAnchor};

use crate::{error::RuntimeError, http};

const INDEX: &str = "index.json";
const SIGNATURE_EXT: &str = ".sig";

/// Откуда читается каталог.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Каталог реестра на диске.
    Local(PathBuf),
    /// Базовый URL без завершающего слеша.
    Remote(String),
}

impl Source {
    fn describe(&self) -> String {
        match self {
            Source::Local(path) => path.display().to_string(),
            Source::Remote(url) => url.clone(),
        }
    }
}

/// Чтение индекса и манифестов с проверкой подписи, если задан `LATTICE_PUBKEY`.
#[derive(Debug)]
pub struct Registry {
    source: Source,
    anchor: Option<PublicKey>,
    verified: bool,
}

impl Registry {
    /// `spec` — путь к папке реестра (или к `index.json`) либо `https://`-базовый URL.
    pub fn open(spec: &str) -> Result<Self, RuntimeError> {
        let spec = expand_tilde(spec, home_dir().as_deref());
        let source = if spec.starts_with("https://") || spec.starts_with("http://") {
            Source::Remote(spec.trim_end_matches('/').to_owned())
        } else {
            let path = PathBuf::from(spec);
            let dir = if path.is_file() {
                path.parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf()
            } else {
                path
            };
            Source::Local(dir)
        };

        let anchor = match pubkey_spec() {
            Some(raw) => Some(PublicKey::from_base64(&raw)?),
            None => None,
        };

        Ok(Self {
            source,
            anchor,
            verified: false,
        })
    }

    /// Человекочитаемое описание источника.
    pub fn describe(&self) -> String {
        self.source.describe()
    }

    /// Был ли индекс проверен подписью.
    pub fn is_verified(&self) -> bool {
        self.verified
    }

    /// Есть ли сконфигурированный публичный ключ.
    pub fn requires_signature(&self) -> bool {
        self.anchor.is_some()
    }

    /// Прочитать и провалидировать индекс.
    pub fn index(&mut self) -> Result<RegistryIndex, RuntimeError> {
        let (body, signature) = match &self.source {
            Source::Local(dir) => {
                let index_path = dir.join(INDEX);
                let body = fs::read(&index_path)
                    .map_err(|_| RuntimeError::NoIndex(index_path.display().to_string()))?;
                let sig = fs::read(dir.join(format!("{INDEX}{SIGNATURE_EXT}")))
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok());
                (body, sig)
            }
            Source::Remote(base) => {
                let body = http::get(&format!("{base}/{INDEX}"))?;
                let sig = http::get_optional(&format!("{base}/{INDEX}{SIGNATURE_EXT}"))?
                    .and_then(|bytes| String::from_utf8(bytes).ok());
                (body, sig)
            }
        };

        if let Some(anchor) = &self.anchor {
            anchor.verify(&body, signature.as_deref())?;
            self.verified = true;
        }

        let text = std::str::from_utf8(&body)
            .map_err(|_| RuntimeError::Network("index is not utf-8".into()))?;
        Ok(RegistryIndex::from_json(text)?)
    }

    /// Прочитать манифест по пути из индекса (`projects/<id>.project.json`).
    pub fn manifest(&self, manifest_path: &str) -> Result<ProjectManifest, RuntimeError> {
        let body = match &self.source {
            Source::Local(dir) => fs::read_to_string(dir.join(manifest_path))?,
            Source::Remote(base) => {
                let bytes = http::get(&format!("{base}/{manifest_path}"))?;
                String::from_utf8(bytes)
                    .map_err(|_| RuntimeError::Network("manifest is not utf-8".into()))?
            }
        };

        Ok(ProjectManifest::from_json(&body)?)
    }
}

/// Домашний каталог: на Windows обычно `USERPROFILE`, на остальных — `HOME`.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Развернуть `~/...` в путь от домашнего каталога; `~user` не трогаем.
fn expand_tilde(spec: &str, home: Option<&Path>) -> String {
    for prefix in ["~/", "~\\"] {
        if let Some(rest) = spec.strip_prefix(prefix) {
            if let Some(home) = home {
                return home.join(rest).display().to_string();
            }
        }
    }

    spec.to_owned()
}

/// Публичный ключ: переменная окружения важнее вшитого на этапе сборки.
///
/// `option_env!` позволяет CI-релизу (`LATTICE_PUBKEY` в `release.yml`) запечь ключ в бинарь,
/// а локально тот же ключ можно передать переменной окружения.
fn pubkey_spec() -> Option<String> {
    if let Ok(value) = std::env::var("LATTICE_PUBKEY") {
        let value = value.trim().to_owned();
        if !value.is_empty() {
            return Some(value);
        }
    }

    option_env!("LATTICE_PUBKEY")
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Тот же ключ, что проверяет индекс, — для необязательных подписей артефактов.
pub(crate) fn anchor() -> Result<Option<PublicKey>, RuntimeError> {
    match pubkey_spec() {
        Some(raw) => Ok(Some(PublicKey::from_base64(&raw)?)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::expand_tilde;

    #[test]
    fn tilde_is_expanded_from_home() {
        let home = PathBuf::from("/Users/me");
        assert_eq!(
            expand_tilde("~/lattice-registry", Some(home.as_path())),
            "/Users/me/lattice-registry"
        );
    }

    #[test]
    fn other_user_paths_are_not_expanded() {
        let home = Path::new("/Users/me");
        assert_eq!(
            expand_tilde("~other/registry", Some(home)),
            "~other/registry"
        );
    }

    #[test]
    fn remote_and_plain_paths_are_untouched() {
        let home = Path::new("/Users/me");
        assert_eq!(
            expand_tilde("https://example.com/registry", Some(home)),
            "https://example.com/registry"
        );
        assert_eq!(
            expand_tilde("/tmp/lattice-registry", Some(home)),
            "/tmp/lattice-registry"
        );
    }
}
