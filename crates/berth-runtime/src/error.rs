use berth_core::ProjectId;
use berth_install::{InstallError, PathError, VerifyError};
use berth_registry::TrustError;
use berth_store::{JsonStoreError, PathsError};

/// Всё, что может пойти не так на реальном пути: сеть, диск, архивы.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("paths: {0}")]
    Paths(#[from] PathsError),

    #[error("state: {0}")]
    State(#[from] JsonStoreError),

    #[error("plan: {0}")]
    Plan(#[from] InstallError),

    #[error("check: {0}")]
    Verify(#[from] VerifyError),

    #[error("unsafe path in archive: {0}")]
    UnsafePath(#[from] PathError),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("network: {0}")]
    Network(String),

    #[error("http {status} for {url}")]
    Http { url: String, status: u16 },

    #[error("archive: {0}")]
    Archive(String),

    #[error("strategy `{0}` is not implemented yet")]
    UnsupportedStrategy(String),

    #[error("project {id} has no previous version to roll back to")]
    RollbackUnavailable { id: ProjectId },

    #[error("failed to launch {path}: {message}")]
    LaunchFailed { path: String, message: String },

    #[error("project {0} is not installed")]
    NotInstalled(ProjectId),

    #[error("project {id} has no known executable")]
    NoExecutable { id: ProjectId },

    #[error("artifact url {0} has no file name")]
    NoFileName(String),

    #[error("registry index: {0}")]
    Index(#[from] berth_core::Error),

    #[error("signature: {0}")]
    Trust(#[from] TrustError),

    #[error("registry index not found at {0}")]
    NoIndex(String),
}
