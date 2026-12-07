//! Реальный движок Lattice: сеть, архивы, атомарная установка и локальное состояние.
//!
//! Крейт стоит на границе «чистого» домена (`lattice-core`), планировщика (`lattice-install`),
//! реестра (`lattice-registry`) и хранилища (`lattice-store`) и связывает их с файловой системой.
//! Им пользуются и desktop-приложение, и CLI, поэтому поведение у них одинаковое.

#![forbid(unsafe_code)]

pub mod archive;
pub mod error;
pub mod http;
pub mod registry;
pub mod runtime;

pub use archive::extract_archive;
pub use error::RuntimeError;
pub use http::HttpTransport;
pub use registry::{Registry, Source};
pub use runtime::{
    CancelToken, InstallOutcome, InstallProgress, InstallStage, Runtime, find_executable,
    needs_update,
};
