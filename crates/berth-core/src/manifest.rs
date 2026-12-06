use std::{fmt, str::FromStr};

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::{Error, Result, strategy::InstallStrategy, target::Target};

/// Версия схемы манифеста, которую понимает этот билд.
pub const SCHEMA_VERSION: u32 = 1;

/// Идентификатор проекта: kebab-case, 2..=48 символов, только `[a-z0-9-]`.
///
/// Идентификатор попадает в пути на диске, поэтому валидируется строго.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectId(String);

impl ProjectId {
    /// Проверить и обернуть строку в идентификатор.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let raw = raw.into();

        let reason = if !(2..=48).contains(&raw.len()) {
            Some("length must be between 2 and 48 characters")
        } else if !raw
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            Some("only lowercase ascii letters, digits and '-' are allowed")
        } else if raw.starts_with('-') || raw.ends_with('-') {
            Some("must start and end with a letter or digit")
        } else {
            None
        };

        match reason {
            Some(reason) => Err(Error::InvalidProjectId { value: raw, reason }),
            None => Ok(Self(raw)),
        }
    }

    /// Строковое представление.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ProjectId {
    type Err = Error;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Self::new(value)
    }
}

/// Канал релиза: стабильный, бета, ночной.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
    Nightly,
}

impl Channel {
    /// Строковое представление, совпадающее с сериализацией.
    pub const fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Beta => "beta",
            Channel::Nightly => "nightly",
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Конкретный файл релиза под конкретную платформу.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    /// Под какую ОС и архитектуру собран файл.
    pub target: Target,
    /// Прямая ссылка на файл, только `https://`.
    pub url: String,
    /// SHA-256 сумма файла, 64 hex-символа в нижнем регистре.
    pub sha256: String,
    /// Размер файла в байтах, проверяется вместе с хэшем.
    pub size_bytes: u64,
    /// Необязательная подпись артефакта (base64), усиливает модель доверия.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Как именно ставить этот файл.
    pub install: InstallStrategy,
}

impl Artifact {
    /// Проверить поля артефакта.
    pub fn validate(&self) -> Result<()> {
        if !self.url.starts_with("https://") {
            return Err(Error::InsecureUrl {
                value: self.url.clone(),
            });
        }

        let is_sha256 =
            self.sha256.len() == 64 && self.sha256.chars().all(|c| c.is_ascii_hexdigit());
        if !is_sha256 {
            return Err(Error::InvalidSha256 {
                target: self.target,
            });
        }

        if self.size_bytes == 0 {
            return Err(Error::Empty("sizeBytes"));
        }

        Ok(())
    }
}

/// Один выпущенный релиз проекта.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// Версия в формате semver.
    pub version: Version,
    /// Канал релиза, по умолчанию стабильный.
    #[serde(default)]
    pub channel: Channel,
    /// Дата публикации в миллисекундах Unix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at_ms: Option<i64>,
    /// Ссылка на заметки к релизу.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_url: Option<String>,
    /// Список артефактов под разные платформы.
    pub artifacts: Vec<Artifact>,
}

impl Release {
    /// Найти артефакт под конкретную платформу.
    pub fn artifact_for(&self, target: Target) -> Option<&Artifact> {
        self.artifacts
            .iter()
            .find(|artifact| artifact.target == target)
    }
}

/// Полное описание проекта в реестре.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectManifest {
    /// Версия схемы; приложение отказывается читать более новые.
    pub schema_version: u32,
    /// Стабильный идентификатор проекта.
    pub id: ProjectId,
    /// Человекочитаемое имя.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// Репозиторий-источник, из которого бот берёт релизы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Релизы, новые сверху.
    pub releases: Vec<Release>,
}

impl ProjectManifest {
    /// Разобрать манифест из JSON и провалидировать.
    pub fn from_json(raw: &str) -> Result<Self> {
        let manifest: Self = serde_json::from_str(raw)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Проверить инварианты манифеста.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema {
                found: self.schema_version,
                supported: SCHEMA_VERSION,
            });
        }

        if self.name.trim().is_empty() {
            return Err(Error::Empty("name"));
        }

        if self.releases.is_empty() {
            return Err(Error::NoReleases(self.id.clone()));
        }

        let mut seen = Vec::with_capacity(self.releases.len());
        for release in &self.releases {
            if seen.contains(&&release.version) {
                return Err(Error::DuplicateVersion {
                    id: self.id.clone(),
                    version: release.version.to_string(),
                });
            }
            seen.push(&release.version);

            for artifact in &release.artifacts {
                artifact.validate()?;
            }
        }

        Ok(())
    }

    /// Последний релиз в канале (не новее `max` включительно).
    pub fn latest(&self, channel: Channel) -> Option<&Release> {
        self.releases
            .iter()
            .filter(|release| release.channel == channel)
            .max_by(|a, b| a.version.cmp(&b.version))
    }

    /// Последний релиз в канале, где есть артефакт под указанную платформу.
    pub fn latest_for(&self, channel: Channel, target: Target) -> Option<(&Release, &Artifact)> {
        self.releases
            .iter()
            .filter(|release| release.channel == channel)
            .filter_map(|release| {
                release
                    .artifact_for(target)
                    .map(|artifact| (release, artifact))
            })
            .max_by(|a, b| a.0.version.cmp(&b.0.version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProjectManifest {
        ProjectManifest::from_json(include_str!("../tests/fixtures/sample.project.json"))
            .unwrap_or_else(|err| panic!("fixture must be valid: {err}"))
    }

    #[test]
    fn fixture_parses() {
        let manifest = sample();
        assert_eq!(manifest.id.as_str(), "lyrix");
        assert_eq!(manifest.releases.len(), 2);
    }

    #[test]
    fn latest_picks_highest_version_in_channel() {
        let manifest = sample();
        let stable = manifest
            .latest(Channel::Stable)
            .map(|r| r.version.to_string());
        assert_eq!(stable.as_deref(), Some("1.4.0"));

        let beta = manifest
            .latest(Channel::Beta)
            .map(|r| r.version.to_string());
        assert_eq!(beta.as_deref(), Some("2.0.0-beta.1"));
    }

    #[test]
    fn latest_for_skips_release_without_target() {
        let manifest = sample();
        let target = Target::new(crate::Os::Windows, crate::Arch::Aarch64);
        assert!(manifest.latest_for(Channel::Stable, target).is_none());
    }

    #[test]
    fn rejects_insecure_url() {
        let mut manifest = sample();
        manifest.releases[0].artifacts[0].url = "http://example.com/app.zip".into();
        assert!(matches!(
            manifest.validate(),
            Err(Error::InsecureUrl { .. })
        ));
    }

    #[test]
    fn rejects_bad_sha256() {
        let mut manifest = sample();
        manifest.releases[0].artifacts[0].sha256 = "abc".into();
        assert!(matches!(
            manifest.validate(),
            Err(Error::InvalidSha256 { .. })
        ));
    }

    #[test]
    fn rejects_duplicate_versions() {
        let mut manifest = sample();
        let clone = manifest.releases[0].clone();
        manifest.releases.push(clone);
        assert!(matches!(
            manifest.validate(),
            Err(Error::DuplicateVersion { .. })
        ));
    }

    #[test]
    fn project_id_rules() {
        assert!(ProjectId::new("lyrix").is_ok());
        assert!(ProjectId::new("a").is_err());
        assert!(ProjectId::new("-abc").is_err());
        assert!(ProjectId::new("Abc").is_err());
        assert!(ProjectId::new("ab/cd").is_err());
        assert!(ProjectId::new("a".repeat(49)).is_err());
    }

    #[test]
    fn rejects_future_schema() {
        let mut manifest = sample();
        manifest.schema_version = SCHEMA_VERSION + 1;
        assert!(matches!(
            manifest.validate(),
            Err(Error::UnsupportedSchema { .. })
        ));
    }
}
