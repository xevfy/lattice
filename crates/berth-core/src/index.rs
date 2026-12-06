use semver::Version;
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    manifest::{ProjectId, SCHEMA_VERSION},
    target::Target,
};

/// Лёгкая запись каталога: то, что нужно, чтобы открыть UI без загрузки всех манифестов.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexProject {
    pub id: ProjectId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Последняя стабильная версия (или самая новая, если стабильных нет).
    pub latest: Version,
    /// Путь до полного манифеста относительно корня реестра.
    pub manifest_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Платформы, под которые есть артефакты.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Target>,
}

/// Корневой документ реестра.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryIndex {
    pub schema_version: u32,
    /// Когда индекс был собран, миллисекунды Unix.
    pub generated_at_ms: i64,
    #[serde(default)]
    pub projects: Vec<IndexProject>,
}

impl RegistryIndex {
    /// Загрузить индекс из JSON и проверить версию схемы.
    pub fn from_json(raw: &str) -> Result<Self> {
        let index: Self = serde_json::from_str(raw)?;
        index.validate()?;
        Ok(index)
    }

    /// Проверить совместимость схемы.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema {
                found: self.schema_version,
                supported: SCHEMA_VERSION,
            });
        }
        Ok(())
    }

    /// Найти проект по идентификатору.
    pub fn find(&self, id: &str) -> Option<&IndexProject> {
        self.projects
            .iter()
            .find(|project| project.id.as_str() == id)
    }

    /// Проекты, отсортированные по имени (для стабильного UI).
    pub fn sorted(mut self) -> Self {
        self.projects
            .sort_by_key(|project| project.name.to_lowercase());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{
      "schemaVersion": 1,
      "generatedAtMs": 1767225600000,
      "projects": [
        {
          "id": "lyrix",
          "name": "Lyrix",
          "summary": "Lyrics in the menu bar",
          "latest": "1.4.0",
          "manifestPath": "projects/lyrix.project.json",
          "tags": ["macos", "music"],
          "targets": [{ "os": "macos", "arch": "aarch64" }]
        }
      ]
    }"#;

    #[test]
    fn parses_index() {
        let index = RegistryIndex::from_json(INDEX).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(index.projects.len(), 1);
        assert_eq!(index.find("lyrix").map(|p| p.name.as_str()), Some("Lyrix"));
        assert!(index.find("nope").is_none());
    }

    #[test]
    fn rejects_newer_schema() {
        let raw = INDEX.replace("\"schemaVersion\": 1", "\"schemaVersion\": 99");
        assert!(matches!(
            RegistryIndex::from_json(&raw),
            Err(Error::UnsupportedSchema { found: 99, .. })
        ));
    }
}
