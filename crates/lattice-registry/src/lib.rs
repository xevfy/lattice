//! Загрузка реестра: сеть спрятана за трейтом [`Transport`], доверие — за [`TrustAnchor`].
//!
//! Крейт не знает про конкретный HTTP-клиент: `reqwest` подключается в приложении. Благодаря этому
//! логика «скачать индекс, проверить подпись, закэшировать» тестируется без сети.

#![forbid(unsafe_code)]

pub mod client;
pub mod transport;
pub mod trust;

pub use client::{RegistryClient, RegistryError};
pub use transport::{Fetched, Transport, TransportError};
pub use trust::{PublicKey, TrustAnchor, TrustError};
