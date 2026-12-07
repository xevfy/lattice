use lattice_core::ProjectId;
use lattice_install::{InstallError, PathError, VerifyError};
use lattice_registry::TrustError;
use lattice_store::{PathsError, StateError};

/// Всё, что может пойти не так на реальном пути: сеть, диск, архивы.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("paths: {0}")]
    Paths(#[from] PathsError),

    #[error("state: {0}")]
    State(#[from] StateError),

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

    #[error("installer format `{0}` is not supported on this platform")]
    UnsupportedInstallerFormat(String),

    #[error("install cancelled")]
    Cancelled,

    #[error("package manager `{0}` is not installed")]
    PackageManagerMissing(String),

    #[error("package manager {manager} failed: {message}")]
    PackageManagerFailed { manager: String, message: String },

    #[error("installer {path} failed: {message}")]
    InstallerFailed { path: String, message: String },

    #[error("project {id} has no previous version to roll back to")]
    RollbackUnavailable { id: ProjectId },

    #[error("failed to launch {path}: {message}")]
    LaunchFailed { path: String, message: String },

    #[error("project {0} is not installed")]
    NotInstalled(ProjectId),

    #[error("project {id} has no known executable")]
    NoExecutable { id: ProjectId },

    #[error(
        "project {id} is installed by a system package manager or installer: launch it from the app menu"
    )]
    ExternalExecutableUnknown { id: ProjectId },

    #[error("artifact url {0} has no file name")]
    NoFileName(String),

    #[error("artifact is signed but no public key is configured (set LATTICE_PUBKEY)")]
    SignatureWithoutKey,

    #[error("registry index: {0}")]
    Index(#[from] lattice_core::Error),

    #[error("signature: {0}")]
    Trust(#[from] TrustError),

    #[error("registry index not found at {0}")]
    NoIndex(String),
}
