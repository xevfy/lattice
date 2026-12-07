//! Локальное состояние: где что установлено и как откатиться на прошлую версию.

#![forbid(unsafe_code)]

pub mod json;
pub mod paths;
pub mod settings;
pub mod sqlite;
pub mod state;

pub use json::{JsonStore, JsonStoreError};
pub use paths::{Paths, PathsError};
pub use settings::{Settings, SettingsError};
pub use sqlite::{SqliteError, SqliteStore};
pub use state::{InstalledApp, MemoryStore, StateError, StateStore};
