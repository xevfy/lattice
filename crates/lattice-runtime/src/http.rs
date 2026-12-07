//! Тонкая обёртка над HTTP-клиентом: ровно то, что нужно реестру и загрузчику.

use std::io::Read;

use crate::error::RuntimeError;

/// Потолок на размер одного файла, чтобы не съесть память на случайной ссылке.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

pub struct Reply {
    pub body: Vec<u8>,
    pub etag: Option<String>,
}

fn body_of(response: ureq::http::Response<ureq::Body>) -> Result<Reply, RuntimeError> {
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    let mut body = response.into_body();
    let bytes = body
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|err| RuntimeError::Network(err.to_string()))?;

    Ok(Reply { body: bytes, etag })
}

fn map_err(url: &str, err: ureq::Error) -> RuntimeError {
    match err {
        ureq::Error::StatusCode(status) => RuntimeError::Http {
            url: url.to_owned(),
            status,
        },
        other => RuntimeError::Network(format!("{other}")),
    }
}

/// GET, где 304 превращается в `None`.
pub fn get_if_changed(url: &str, etag: Option<&str>) -> Result<Option<Reply>, RuntimeError> {
    let mut request = ureq::get(url);

    if let Some(etag) = etag {
        request = request.header("if-none-match", etag);
    }

    match request.call() {
        Ok(response) if response.status().as_u16() == 304 => Ok(None),
        Ok(response) => body_of(response).map(Some),
        Err(err) => Err(map_err(url, err)),
    }
}

/// GET, где 404 — это `Ok(None)` (например, подписи может не быть).
pub fn get_optional(url: &str) -> Result<Option<Vec<u8>>, RuntimeError> {
    match ureq::get(url).call() {
        Ok(response) if response.status().as_u16() == 404 => Ok(None),
        Ok(response) => body_of(response).map(|reply| Some(reply.body)),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(err) => Err(map_err(url, err)),
    }
}

/// Обычный GET: 404 и прочие статусы — ошибка.
pub fn get(url: &str) -> Result<Vec<u8>, RuntimeError> {
    match ureq::get(url).call() {
        Ok(response) if (200..300).contains(&response.status().as_u16()) => {
            body_of(response).map(|reply| reply.body)
        }
        Ok(response) => Err(RuntimeError::Http {
            url: url.to_owned(),
            status: response.status().as_u16(),
        }),
        Err(err) => Err(map_err(url, err)),
    }
}

/// GET с прогрессом: отдаёт (сколько получено, сколько обещано) по мере чтения.
///
/// `cancelled` проверяется между чанками, поэтому отмена не ждёт конца загрузки.
pub fn download(
    url: &str,
    mut on_progress: impl FnMut(u64, Option<u64>),
    mut cancelled: impl FnMut() -> bool,
) -> Result<Vec<u8>, RuntimeError> {
    match ureq::get(url).call() {
        Ok(response) if (200..300).contains(&response.status().as_u16()) => {
            let total = response.body().content_length();
            let body = response.into_body();
            let mut reader = body.into_reader();

            let mut out = Vec::with_capacity(total.unwrap_or(0).min(MAX_BYTES) as usize);
            let mut chunk = vec![0u8; 64 * 1024];

            loop {
                if cancelled() {
                    return Err(RuntimeError::Cancelled);
                }

                let read = reader
                    .read(&mut chunk)
                    .map_err(|err| RuntimeError::Network(err.to_string()))?;
                if read == 0 {
                    break;
                }

                out.extend_from_slice(&chunk[..read]);

                if out.len() as u64 > MAX_BYTES {
                    return Err(RuntimeError::Network(
                        "artifact is larger than the limit".to_owned(),
                    ));
                }

                on_progress(out.len() as u64, total);
            }

            Ok(out)
        }
        Ok(response) => Err(RuntimeError::Http {
            url: url.to_owned(),
            status: response.status().as_u16(),
        }),
        Err(err) => Err(map_err(url, err)),
    }
}

/// Реализация [`lattice_registry::Transport`] для настоящего HTTP.
pub struct HttpTransport;

impl lattice_registry::Transport for HttpTransport {
    fn get(
        &self,
        url: &str,
        etag: Option<&str>,
    ) -> Result<Option<lattice_registry::Fetched>, lattice_registry::TransportError> {
        match get_if_changed(url, etag) {
            Ok(None) => Ok(None),
            Ok(Some(reply)) => Ok(Some(lattice_registry::Fetched {
                body: reply.body,
                etag: reply.etag,
                signature: None,
            })),
            Err(err) => Err(lattice_registry::TransportError::Request {
                url: url.to_owned(),
                message: err.to_string(),
            }),
        }
    }
}
