//! Планирование и проверка установки. Никакого ввода-вывода: только решения и инспекция байтов.

#![forbid(unsafe_code)]

pub mod hash;
pub mod path;
pub mod plan;

pub use hash::{Sha256Hasher, VerifyError, verify_bytes};
pub use path::{PathError, safe_relative_path};
pub use plan::{InstallError, InstallPlan, PlanStep, plan, plan_version};
