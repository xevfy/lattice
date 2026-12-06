/// Успешный ответ сети.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// Тело ответа.
    pub body: Vec<u8>,
    /// ETag для условных запросов.
    pub etag: Option<String>,
    /// Отделённая подпись (base64), если сервер её отдал.
    pub signature: Option<String>,
}

/// Ошибка транспорта.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("request to {url} failed: {message}")]
    Request { url: String, message: String },

    #[error("http status {status} for {url}")]
    Status { url: String, status: u16 },
}

/// Минимальный HTTP-контракт, нужный реестру.
///
/// `Ok(None)` означает `304 Not Modified`: тело не изменилось, работаем с кэшем.
pub trait Transport {
    /// Получить документ по адресу, передав `etag` для условного запроса.
    fn get(&self, url: &str, etag: Option<&str>) -> Result<Option<Fetched>, TransportError>;
}

/// Транспорт без сети: всегда возвращает заранее подготовленный ответ. Используется в тестах
/// и для офлайн-демо.
#[derive(Debug, Clone)]
pub struct StaticTransport {
    /// Что вернуть на следующий вызов.
    pub response: Option<Fetched>,
}

impl StaticTransport {
    /// Создать транспорт с фиксированным телом.
    pub fn new(body: impl Into<Vec<u8>>, signature: Option<&str>) -> Self {
        Self {
            response: Some(Fetched {
                body: body.into(),
                etag: Some("\"v1\"".into()),
                signature: signature.map(str::to_owned),
            }),
        }
    }
}

impl Transport for StaticTransport {
    fn get(&self, _url: &str, _etag: Option<&str>) -> Result<Option<Fetched>, TransportError> {
        Ok(self.response.clone())
    }
}
