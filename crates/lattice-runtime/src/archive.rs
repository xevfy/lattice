//! Распаковка zip, tar.gz и tar.xz с защитой от выхода за пределы каталога.

use std::{
    fs,
    io::{BufReader, Cursor, Read, Write},
    path::{Path, PathBuf},
};

use lattice_install::safe_relative_path;

use crate::error::RuntimeError;

/// Потолок на распакованный объём: архивы бывают «бомбами», а память не бесконечна.
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;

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

/// Распаковать zip, tar.gz или tar.xz в `dest`.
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
        let decoder = flate2::read::GzDecoder::new(Cursor::new(bytes));
        return extract_tar(decoder, dest, strip_prefix);
    }

    if bytes.starts_with(&XZ_MAGIC) {
        return extract_tar_xz(bytes, dest, strip_prefix);
    }

    Err(RuntimeError::Archive(
        "unknown archive format (expected zip, tar.gz or tar.xz)".into(),
    ))
}

const XZ_MAGIC: [u8; 6] = [0xfd, b'7', b'z', b'X', b'Z', 0x00];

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

fn extract_tar_xz(
    bytes: &[u8],
    dest: &Path,
    strip_prefix: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut plain = Vec::new();
    {
        let mut writer = CappedWriter::new(&mut plain, MAX_UNPACKED);
        lzma_rs::xz_decompress(&mut BufReader::new(Cursor::new(bytes)), &mut writer)
            .map_err(|err| RuntimeError::Archive(format!("xz: {err}")))?;
    }

    extract_tar(Cursor::new(plain), dest, strip_prefix)
}

fn extract_tar(
    reader: impl Read,
    dest: &Path,
    strip_prefix: Option<&str>,
) -> Result<(), RuntimeError> {
    let mut archive = tar::Archive::new(reader);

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

/// Писатель с потолком на объём: xz-распаковка идёт в память, но не бесконечно.
struct CappedWriter<'a> {
    inner: &'a mut Vec<u8>,
    cap: u64,
}

impl<'a> CappedWriter<'a> {
    fn new(inner: &'a mut Vec<u8>, cap: u64) -> Self {
        Self { inner, cap }
    }
}

impl Write for CappedWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.inner.len() as u64 + buf.len() as u64 > self.cap {
            return Err(std::io::Error::other("unpacked size limit exceeded"));
        }

        self.inner.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tar() -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());

        let body = b"#!/bin/sh\necho hi\n";
        let mut header = tar::Header::new_gnu();
        header.set_path("app-1.0.0/bin/demo").unwrap();
        header.set_size(body.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append(&header, &body[..]).unwrap();

        let mut readme = tar::Header::new_gnu();
        readme.set_path("app-1.0.0/README.md").unwrap();
        readme.set_size(3);
        readme.set_mode(0o644);
        readme.set_cksum();
        builder.append(&readme, &b"doc"[..]).unwrap();

        builder.into_inner().unwrap()
    }

    #[test]
    fn extracts_tar_xz_and_strips_prefix() {
        let tar = sample_tar();
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut Cursor::new(&tar), &mut xz).unwrap();

        let dir = std::env::temp_dir().join(format!("lattice-xz-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        extract_archive(&xz, &dir, Some("app-1.0.0")).unwrap();

        let exe = dir.join("bin/demo");
        assert_eq!(fs::read_to_string(&exe).unwrap(), "#!/bin/sh\necho hi\n");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&exe).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0, "executable bit must survive");
        }

        assert!(dir.join("README.md").is_file());
        fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn rejects_unknown_format() {
        let dir = std::env::temp_dir().join(format!("lattice-archive-test-{}", std::process::id()));
        let result = extract_archive(b"not an archive", &dir, None);
        assert!(matches!(result, Err(RuntimeError::Archive(_))));
    }
}
