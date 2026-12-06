use std::path::{Component, Path, PathBuf};

/// Ошибка небезопасного пути при распаковке.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("path is empty")]
    Empty,

    #[error("path {0:?} is absolute")]
    Absolute(String),

    #[error("path {0:?} escapes the install directory")]
    Traversal(String),

    #[error("path {0:?} contains unsupported component")]
    Unsupported(String),
}

/// Нормализовать путь внутри архива, отвергнув zip-slip (`..`, абсолютные пути, префиксы диска).
pub fn safe_relative_path(raw: &Path) -> Result<PathBuf, PathError> {
    if raw.as_os_str().is_empty() {
        return Err(PathError::Empty);
    }

    let mut out = PathBuf::new();

    for component in raw.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(PathError::Traversal(raw.display().to_string()));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(PathError::Absolute(raw.display().to_string()));
            }
        }
    }

    if out.as_os_str().is_empty() {
        return Err(PathError::Empty);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_normal_paths() {
        assert_eq!(
            safe_relative_path(Path::new("app/bin/tool")),
            Ok(PathBuf::from("app/bin/tool"))
        );
        assert_eq!(
            safe_relative_path(Path::new("./app/./tool")),
            Ok(PathBuf::from("app/tool"))
        );
    }

    #[test]
    fn rejects_traversal() {
        assert!(matches!(
            safe_relative_path(Path::new("../../etc/passwd")),
            Err(PathError::Traversal(_))
        ));
        assert!(matches!(
            safe_relative_path(Path::new("app/../../evil")),
            Err(PathError::Traversal(_))
        ));
    }

    #[test]
    fn rejects_absolute() {
        assert!(matches!(
            safe_relative_path(Path::new("/etc/passwd")),
            Err(PathError::Absolute(_))
        ));
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(safe_relative_path(Path::new("")), Err(PathError::Empty));
        assert_eq!(safe_relative_path(Path::new("./")), Err(PathError::Empty));
    }
}
