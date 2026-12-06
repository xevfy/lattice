//! Распаковка zip и tar.gz с защитой от выхода за пределы каталога.

use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

use berth_install::safe_relative_path;

use crate::error::RuntimeError;

fn normalise(name: &str) -> String {
    let name = name.replace('\\', "/");
    let name = name.trim_start_matches("./");
    name.to_owned()
}

/// Привести имя записи архива к безопасному относительному пути с учётом `strip_prefix`.
fn map_entry(name: &str, strip_prefix: Option<&str>) -> Result<Option<PathBuf>, RuntimeError> {
    let name = normalise(name);

    let name = match strip_prefix {
        Some(prefix) => {
            let prefix = normalise(prefix);
            let prefix = prefix.trim_end_matches('/');
            if prefix.is_empty() {
                name
            } else if let Some(rest) = name.strip_prefix(prefix) {
                rest.trim_start_matches('/').to_owned()
            } else {
                // Запись лежит вне срезаемой папки — она нам не нужна.
                return Ok(None);
            }
        }
        None => name,
    };

    if name.is_empty() || name.ends_with('/') {
        return Ok(None);
    }

    Ok(Some(safe_relative_path(Path::new(&name))?))
}

fn write_file(
    dest: &Path,
    path: &Path,
    mut data: impl Read,
    mode: Option<u32>,
) -> Result<(), RuntimeError> {
    let target = dest.join(path);

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut file = fs::File::create(&target)?;
    std::io::copy(&mut data, &mut file)?;

    #[cfg(unix)]
    if mode.is_some_and(|mode| mode & 0o111 != 0) {
        set_mode(&target, 0o755)?;
    }
    #[cfg(not(unix))]
    let _ = mode;

    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), RuntimeError> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(mode);
    fs::set_permissions(path, permissions)?;
    Ok(())
}

/// Распаковать zip или tar.gz в `dest`.
pub fn extract_archive(
    bytes: &[u8],
    dest: &Path,
    strip_prefix: Option<&str>,
) -> Result<(), RuntimeError> {
    fs::create_dir_all(dest)?;

    if bytes.starts_with(b"PK\x03\x04") {
        return extract_zip(bytes, dest, strip_prefix);
    }

    if bytes.starts_with(&[0x1f, 0x8b]) {
        return extract_tar_gz(bytes, dest, strip_prefix);
    }

    Err(RuntimeError::Archive(
        "unknown archive format (expected zip or tar.gz)".into(),
    ))
}

fn extract_zip(bytes: &[u8], dest: &Path, strip_prefix: Option<&str>) -> Result<(), RuntimeError> {
    let reader = Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|err| RuntimeError::Archive(format!("zip: {err}")))?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|err| RuntimeError::Archive(format!("zip entry: {err}")))?;

        let raw_name = entry
            .name()
            .map_err(|err| RuntimeError::Archive(format!("zip name: {err}")))?
            .into_owned();
        if entry.is_dir() {
            continue;
        }

        let Some(path) = map_entry(&raw_name, strip_prefix)? else {
            continue;
        };

        write_file(dest, &path, &mut entry, Some(0o644))?;
    }

    Ok(())
}

fn extract_tar_gz(
    bytes: &[u8],
    dest: &Path,
    strip_prefix: Option<&str>,
) -> Result<(), RuntimeError> {
    let decoder = flate2::read::GzDecoder::new(Cursor::new(bytes));
    let mut archive = tar::Archive::new(decoder);

    let entries = archive
        .entries()
        .map_err(|err| RuntimeError::Archive(format!("tar: {err}")))?;

    for entry in entries {
        let mut entry = entry.map_err(|err| RuntimeError::Archive(format!("tar entry: {err}")))?;

        let raw = entry
            .path()
            .map_err(|err| RuntimeError::Archive(err.to_string()))?
            .to_string_lossy()
            .to_string();
        let entry_type = entry.header().entry_type();
        let mode = entry.header().mode().ok();

        let Some(path) = map_entry(&raw, strip_prefix)? else {
            continue;
        };

        if entry_type.is_symlink() {
            continue;
        }

        if entry_type.is_dir() {
            fs::create_dir_all(dest.join(&path))?;
            continue;
        }

        write_file(dest, &path, &mut entry, mode)?;
    }

    Ok(())
}
