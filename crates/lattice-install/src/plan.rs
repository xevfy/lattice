use lattice_core::{
    Artifact, Channel, InstallStrategy, ProjectId, ProjectManifest, Release, Target,
};
use semver::Version;

/// Ошибки построения плана установки.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    #[error("project {id} has no release in channel {channel} for target {target}")]
    NoRelease {
        id: ProjectId,
        channel: Channel,
        target: Target,
    },

    #[error("artifact for {0} is not valid: {1}")]
    InvalidArtifact(Target, String),

    #[error("project {id} has no release {version} for target {target}")]
    VersionNotFound {
        id: ProjectId,
        version: String,
        target: Target,
    },
}

/// Что нужно сделать, чтобы установить проект. Шаги — данные: UI показывает их, исполнитель
/// проигрывает по порядку, тесты проверяют порядок без сети и диска.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanStep {
    /// Скачать файл по адресу, ожидая указанный размер.
    Download { url: String, expected_size: u64 },
    /// Проверить SHA-256 скачанного файла.
    VerifyChecksum { sha256: String },
    /// Подготовить staging-каталог (пустой, на той же файловой системе, что и цель).
    PrepareStaging,
    /// Применить стратегию установки.
    Apply { strategy: InstallStrategy },
    /// Атомарно перенести staging в каталог версии.
    Activate,
    /// Записать установку в локальное состояние.
    Record,
}

/// Готовый план установки конкретной версии проекта.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    /// Проект.
    pub project: ProjectId,
    /// Версия.
    pub version: Version,
    /// Канал, из которого выбрана версия.
    pub channel: Channel,
    /// Выбранный артефакт.
    pub artifact: Artifact,
    /// Релиз целиком (для заметок и откатов).
    pub release: Release,
    /// Шаги по порядку.
    pub steps: Vec<PlanStep>,
}

/// Построить план установки последней подходящей версии.
pub fn plan(
    manifest: &ProjectManifest,
    target: Target,
    channel: Channel,
) -> Result<InstallPlan, InstallError> {
    let (release, artifact) =
        manifest
            .latest_for(channel, target)
            .ok_or_else(|| InstallError::NoRelease {
                id: manifest.id.clone(),
                channel,
                target,
            })?;

    artifact
        .validate()
        .map_err(|err| InstallError::InvalidArtifact(target, err.to_string()))?;

    Ok(InstallPlan {
        project: manifest.id.clone(),
        version: release.version.clone(),
        channel,
        artifact: artifact.clone(),
        release: release.clone(),
        steps: steps_for(artifact),
    })
}

/// План установки конкретной версии — для откатов и проверки «а что там в 15.2.0».
pub fn plan_version(
    manifest: &ProjectManifest,
    target: Target,
    version: &Version,
) -> Result<InstallPlan, InstallError> {
    let release = manifest
        .releases
        .iter()
        .find(|release| &release.version == version)
        .ok_or_else(|| InstallError::VersionNotFound {
            id: manifest.id.clone(),
            version: version.to_string(),
            target,
        })?;

    let artifact = release
        .artifact_for(target)
        .ok_or_else(|| InstallError::NoRelease {
            id: manifest.id.clone(),
            channel: release.channel,
            target,
        })?;

    artifact
        .validate()
        .map_err(|err| InstallError::InvalidArtifact(target, err.to_string()))?;

    Ok(InstallPlan {
        project: manifest.id.clone(),
        version: release.version.clone(),
        channel: release.channel,
        artifact: artifact.clone(),
        release: release.clone(),
        steps: steps_for(artifact),
    })
}

fn steps_for(artifact: &Artifact) -> Vec<PlanStep> {
    vec![
        PlanStep::Download {
            url: artifact.url.clone(),
            expected_size: artifact.size_bytes,
        },
        PlanStep::VerifyChecksum {
            sha256: artifact.sha256.to_lowercase(),
        },
        PlanStep::PrepareStaging,
        PlanStep::Apply {
            strategy: artifact.install.clone(),
        },
        PlanStep::Activate,
        PlanStep::Record,
    ]
}

#[cfg(test)]
mod tests {
    use lattice_core::{Arch, Os};

    use super::*;

    fn manifest() -> ProjectManifest {
        ProjectManifest::from_json(include_str!(
            "../../lattice-core/tests/fixtures/sample.project.json"
        ))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn plans_stable_release_for_macos_arm() {
        let target = Target::new(Os::Macos, Arch::Aarch64);
        let plan = plan(&manifest(), target, Channel::Stable).unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(plan.version, Version::new(1, 4, 0));
        assert_eq!(plan.steps.len(), 6);
        assert!(matches!(
            plan.steps[0],
            PlanStep::Download {
                expected_size: 3145728,
                ..
            }
        ));
        assert!(matches!(plan.steps[1], PlanStep::VerifyChecksum { .. }));
        assert!(matches!(
            plan.steps[3],
            PlanStep::Apply {
                strategy: InstallStrategy::Portable { .. }
            }
        ));
    }

    #[test]
    fn plans_exact_version() {
        let target = Target::new(Os::Macos, Arch::Aarch64);
        let version = Version::parse("2.0.0-beta.1").unwrap_or_else(|e| panic!("{e}"));

        let plan = plan_version(&manifest(), target, &version).unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(plan.version, version);
        assert_eq!(plan.channel, Channel::Beta);
        assert_eq!(plan.steps.len(), 6);
    }

    #[test]
    fn reports_missing_version() {
        let target = Target::new(Os::Macos, Arch::Aarch64);
        let version = Version::new(9, 9, 9);

        assert!(matches!(
            plan_version(&manifest(), target, &version),
            Err(InstallError::VersionNotFound { .. })
        ));
    }

    #[test]
    fn plans_beta_when_asked() {
        let target = Target::new(Os::Macos, Arch::Aarch64);
        let plan = plan(&manifest(), target, Channel::Beta).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(plan.version.to_string(), "2.0.0-beta.1");
    }

    #[test]
    fn fails_without_matching_artifact() {
        let target = Target::new(Os::Windows, Arch::X86_64);
        let result = plan(&manifest(), target, Channel::Stable);
        assert!(matches!(result, Err(InstallError::NoRelease { .. })));
    }
}
