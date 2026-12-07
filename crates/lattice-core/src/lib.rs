//! Доменная модель Lattice: то, что можно описать без сети и файловой системы.
//!
//! Здесь нет ни одного I/O-вызова: манифесты, индекс, целевые платформы и стратегии установки.
//! Благодаря этому модель тестируется целиком и переиспользуется и desktop-приложением, и CLI.

#![forbid(unsafe_code)]

pub mod error;
pub mod index;
pub mod manifest;
pub mod strategy;
pub mod target;

pub use error::{Error, Result};
pub use index::{IndexProject, RegistryIndex};
pub use manifest::{Artifact, Channel, ProjectId, ProjectManifest, Release};
pub use strategy::{InstallStrategy, InstallerFormat, PackageManager};
pub use target::{Arch, Os, Target};
