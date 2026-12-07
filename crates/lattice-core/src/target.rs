use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::Error;

/// Операционная система, под которую собран артефакт.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Linux,
    Windows,
}

impl Os {
    /// Все поддерживаемые ОС в порядке каталога.
    pub const ALL: [Os; 3] = [Os::Macos, Os::Linux, Os::Windows];

    /// Строковое представление, совпадающее с сериализацией.
    pub const fn as_str(self) -> &'static str {
        match self {
            Os::Macos => "macos",
            Os::Linux => "linux",
            Os::Windows => "windows",
        }
    }
}

impl fmt::Display for Os {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Os {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "macos" | "darwin" | "osx" => Ok(Os::Macos),
            "linux" => Ok(Os::Linux),
            "windows" | "win32" => Ok(Os::Windows),
            other => Err(Error::InvalidTarget {
                value: other.to_owned(),
            }),
        }
    }
}

/// Архитектура процессора.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    #[serde(rename = "x86_64")]
    X86_64,
    Aarch64,
}

impl Arch {
    /// Все поддерживаемые архитектуры.
    pub const ALL: [Arch; 2] = [Arch::X86_64, Arch::Aarch64];

    /// Строковое представление, совпадающее с `uname -m` для популярных значений.
    pub const fn as_str(self) -> &'static str {
        match self {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "aarch64",
        }
    }
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Arch {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "x86_64" | "amd64" | "x64" => Ok(Arch::X86_64),
            "aarch64" | "arm64" => Ok(Arch::Aarch64),
            other => Err(Error::InvalidTarget {
                value: other.to_owned(),
            }),
        }
    }
}

/// Пара «ОС + архитектура», под которую подбирается артефакт.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub os: Os,
    pub arch: Arch,
}

impl Target {
    /// Создать цель из ОС и архитектуры.
    pub const fn new(os: Os, arch: Arch) -> Self {
        Self { os, arch }
    }

    /// Цель, на которой собран текущий бинарь.
    pub fn current() -> Self {
        let os = if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        };

        let arch = if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            Arch::X86_64
        };

        Self { os, arch }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.os, self.arch)
    }
}

impl FromStr for Target {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (os, arch) = value.split_once('-').ok_or_else(|| Error::InvalidTarget {
            value: value.to_owned(),
        })?;

        Ok(Self {
            os: os.parse()?,
            arch: arch.parse()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_target_is_known() {
        let target = Target::current();
        assert!(Os::ALL.contains(&target.os));
        assert!(Arch::ALL.contains(&target.arch));
    }

    #[test]
    fn display_and_parse_roundtrip() {
        for os in Os::ALL {
            for arch in Arch::ALL {
                let target = Target::new(os, arch);
                let parsed: Target = target.to_string().parse().unwrap_or_else(|err| {
                    panic!("failed to parse {target}: {err}");
                });
                assert_eq!(target, parsed);
            }
        }
    }

    #[test]
    fn parses_common_aliases() {
        assert_eq!(
            "darwin-aarch64".parse::<Target>(),
            Ok(Target::new(Os::Macos, Arch::Aarch64))
        );
        assert_eq!(
            "windows-amd64".parse::<Target>(),
            Ok(Target::new(Os::Windows, Arch::X86_64))
        );
        assert!("freebsd-x86_64".parse::<Target>().is_err());
    }
}
