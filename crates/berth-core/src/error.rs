use crate::{ProjectId, Target};

/// Ошибки разбора и валидации доменной модели.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("invalid project id {value:?}: {reason}")]
    InvalidProjectId { value: String, reason: &'static str },

    #[error("invalid target {value:?}")]
    InvalidTarget { value: String },

    #[error("unsupported schema version {found}, expected <= {supported}")]
    UnsupportedSchema { found: u32, supported: u32 },

    #[error("field {0} must not be empty")]
    Empty(&'static str),

    #[error("artifact for {target} has invalid sha256 (expected 64 hex chars)")]
    InvalidSha256 { target: Target },

    #[error("artifact url must be absolute https, got {value:?}")]
    InsecureUrl { value: String },

    #[error("project {0} has no releases")]
    NoReleases(ProjectId),

    #[error("project {id} has no artifact for {target}")]
    NoArtifactForTarget { id: ProjectId, target: Target },

    #[error("duplicate version {version} in project {id}")]
    DuplicateVersion { id: ProjectId, version: String },

    #[error("json: {0}")]
    Json(String),
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
