//! `lattice` — тонкий CLI поверх того же движка, что и у desktop-приложения.
//!
//! Нужен, чтобы проверять установку без GUI: скачивание, sha256, распаковку, состояние.

use std::{error::Error, process::ExitCode};

use lattice_core::{Channel, ProjectId, Target};
use lattice_install::{plan, plan_version};
use lattice_runtime::{Registry, Runtime};

type CliResult = Result<(), Box<dyn Error>>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lattice: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> CliResult {
    let mut args = std::env::args().skip(1);

    let mut registry_spec = default_registry();
    let mut channel = Channel::Stable;
    let mut target = Target::current();
    let mut command: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();

    while let Some(arg) = args.next() {
        // Всё, что идёт после команды, — аргументы самой программы (`lattice run rg --version`).
        if command.is_some() {
            positional.push(arg);
            continue;
        }

        match arg.as_str() {
            "--registry" | "-r" => registry_spec = value(&mut args, &arg)?,
            "--channel" | "-c" => channel = parse_channel(&value(&mut args, &arg)?)?,
            "--target" | "-t" => target = value(&mut args, &arg)?.parse()?,
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            "--version" | "-V" => {
                println!("lattice {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown flag `{other}` (see --help)").into());
            }
            other => command = Some(other.to_owned()),
        }
    }

    let Some(command) = command else {
        print_help();
        return Ok(());
    };

    match command.as_str() {
        "list" => list(&registry_spec),
        "show" => show(&registry_spec, &positional, target),
        "install" => install(&registry_spec, &positional, target, channel),
        "update" => update(&registry_spec, &positional, target),
        "rollback" => rollback(&positional),
        "installed" => installed(),
        "which" => which(&positional),
        "run" => run_project(&positional),
        "uninstall" => uninstall(&positional),
        other => Err(format!("unknown command `{other}` (see --help)").into()),
    }
}

/// Источник реестра по умолчанию: окружение → настройки приложения → текущая папка.
///
/// GUI и CLI смотрят в один и тот же `settings.json`, иначе `lattice install`
/// ставил бы не то, что показывает хаб.
fn default_registry() -> String {
    if let Ok(value) = std::env::var("LATTICE_REGISTRY") {
        let value = value.trim().to_owned();
        if !value.is_empty() {
            return value;
        }
    }

    if let Ok(paths) = lattice_store::Paths::current() {
        if let Some(spec) = lattice_store::Settings::load(&paths.root).registry() {
            return spec.to_owned();
        }
    }

    ".".to_owned()
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, Box<dyn Error>> {
    args.next()
        .ok_or_else(|| format!("flag `{flag}` needs a value").into())
}

fn parse_channel(raw: &str) -> Result<Channel, Box<dyn Error>> {
    match raw {
        "stable" => Ok(Channel::Stable),
        "beta" => Ok(Channel::Beta),
        "nightly" => Ok(Channel::Nightly),
        other => Err(format!("unknown channel `{other}` (stable, beta, nightly)").into()),
    }
}

fn open_registry(spec: &str) -> Result<Registry, Box<dyn Error>> {
    let registry = Registry::open(spec)?;

    if !registry.requires_signature() {
        eprintln!("lattice: note: LATTICE_PUBKEY is not set, registry signature is not verified");
    }

    Ok(registry)
}

fn list(spec: &str) -> CliResult {
    let mut registry = open_registry(spec)?;
    let index = registry.index()?;

    println!(
        "registry: {}{}",
        registry.describe(),
        if registry.is_verified() {
            " (signature verified)"
        } else {
            ""
        }
    );
    println!();

    if index.projects.is_empty() {
        println!("no projects in the registry");
        return Ok(());
    }

    for project in &index.projects {
        let targets = project
            .targets
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");

        println!(
            "{:<20} {:<12} {:<24} {}",
            project.id.as_str(),
            project.latest.to_string(),
            project.name,
            targets
        );
    }

    Ok(())
}

fn show(spec: &str, positional: &[String], target: Target) -> CliResult {
    let raw_id = positional
        .first()
        .ok_or("usage: lattice show <project>")?
        .as_str();

    let mut registry = open_registry(spec)?;
    let index = registry.index()?;
    let project = index
        .find(raw_id)
        .ok_or_else(|| format!("project `{raw_id}` is not in the registry"))?;

    let manifest = registry.manifest(&project.manifest_path)?;

    println!("{} — {}", manifest.name, manifest.id);
    if let Some(summary) = &manifest.summary {
        println!("{summary}");
    }
    if let Some(source) = &manifest.source {
        println!("source: {source}");
    }
    println!("manifest: {}", project.manifest_path);
    println!();

    for release in &manifest.releases {
        println!(
            "{}  {:<8} {} artifact(s)",
            release.version,
            release.channel.as_str(),
            release.artifacts.len()
        );

        if release.channel == Channel::Stable {
            match release.artifact_for(target) {
                Some(artifact) => println!(
                    "  {target}: {} [{}] {} bytes",
                    artifact.url,
                    artifact.install.kind(),
                    artifact.size_bytes
                ),
                None => println!("  {target}: no artifact"),
            }
        }
    }

    Ok(())
}

fn install(spec: &str, positional: &[String], target: Target, channel: Channel) -> CliResult {
    let (raw_id, version) = parse_install_args(positional)?;

    let mut registry = open_registry(spec)?;
    let index = registry.index()?;
    let project = index
        .find(raw_id)
        .ok_or_else(|| format!("project `{raw_id}` is not in the registry"))?;
    let manifest = registry.manifest(&project.manifest_path)?;

    let plan = match &version {
        Some(version) => plan_version(&manifest, target, version)?,
        None => plan(&manifest, target, channel)?,
    };

    println!("installing {} {} for {target}", plan.project, plan.version);
    match &plan.artifact.install {
        lattice_core::InstallStrategy::PackageManager { manager, package } => {
            println!("  package manager: {manager} ({package})");
        }
        lattice_core::InstallStrategy::NativeInstaller { format, .. } => {
            println!("  installer: {format} — {}", plan.artifact.url);
            println!("  sha256: {}", plan.artifact.sha256);
        }
        strategy => {
            println!("  artifact: {}", plan.artifact.url);
            println!("  size: {} bytes", plan.artifact.size_bytes);
            println!("  sha256: {}", plan.artifact.sha256);
            println!("  strategy: {strategy}");
        }
    }
    println!();

    let mut runtime = Runtime::open()?;
    let outcome = match &version {
        Some(version) => runtime.install_version_with_progress(
            &manifest,
            target,
            version,
            &mut stage_logger(),
        )?,
        None => runtime.install_with_progress(&manifest, target, channel, &mut stage_logger())?,
    };

    println!("installed {} {}", outcome.id, outcome.version);
    println!("  dir: {}", outcome.dir.display());
    println!("  bytes: {}", outcome.downloaded_bytes);
    if let Some(exe) = &outcome.executable {
        println!("  executable: {}", exe.display());
    }

    Ok(())
}

/// Печать этапов установки по одному разу: не спамим проценты в терминал.
fn stage_logger() -> impl FnMut(lattice_runtime::InstallProgress) {
    let mut last: Option<&'static str> = None;

    move |progress| {
        let stage = progress.stage.as_str();
        if last != Some(stage) {
            last = Some(stage);
            eprintln!("  {stage}");
        }
    }
}

fn update(spec: &str, positional: &[String], target: Target) -> CliResult {
    let mut registry = open_registry(spec)?;
    let index = registry.index()?;
    let mut runtime = Runtime::open()?;

    let ids: Vec<String> = if positional.is_empty() {
        runtime
            .store
            .list()
            .into_iter()
            .map(|app| app.id.to_string())
            .collect()
    } else {
        positional.to_vec()
    };

    if ids.is_empty() {
        println!("nothing installed yet");
        return Ok(());
    }

    let mut failures = 0;

    for raw in ids {
        let Some(project) = index.find(&raw) else {
            eprintln!("{raw}: not in the registry");
            failures += 1;
            continue;
        };

        let manifest = registry.manifest(&project.manifest_path)?;

        match runtime.update(&manifest, target) {
            Ok(Some(outcome)) => {
                println!("{} → {}", outcome.id, outcome.version);
            }
            Ok(None) => {
                println!("{}: already up to date", manifest.id);
            }
            Err(err) => {
                eprintln!("{}: {err}", manifest.id);
                failures += 1;
            }
        }
    }

    if failures > 0 {
        return Err(format!("{failures} update(s) failed").into());
    }

    Ok(())
}

fn rollback(positional: &[String]) -> CliResult {
    let id = parse_id(positional, "rollback")?;
    let mut runtime = Runtime::open()?;
    let outcome = runtime.rollback(&id)?;

    println!("rolled back {} to {}", outcome.id, outcome.version);
    println!("  dir: {}", outcome.dir.display());

    Ok(())
}

fn installed() -> CliResult {
    let runtime = Runtime::open()?;
    let apps = runtime.store.list();

    if apps.is_empty() {
        println!("nothing installed yet");
        return Ok(());
    }

    for app in apps {
        println!(
            "{:<20} {:<12} {} -> {}",
            app.id.as_str(),
            app.version.to_string(),
            app.channel.as_str(),
            app.install_dir
        );
    }

    Ok(())
}

fn which(positional: &[String]) -> CliResult {
    let id = parse_id(positional, "which")?;
    let runtime = Runtime::open()?;
    println!("{}", runtime.executable_path(&id)?.display());
    Ok(())
}

fn run_project(positional: &[String]) -> CliResult {
    let id = parse_id(positional, "run")?;
    let runtime = Runtime::open()?;

    let mut command = runtime.command(&id)?;
    command.args(&positional[1..]);

    let status = command.status()?;
    if !status.success() {
        return Err(format!("{id} exited with {status}").into());
    }

    Ok(())
}

fn uninstall(positional: &[String]) -> CliResult {
    let id = parse_id(positional, "uninstall")?;
    let mut runtime = Runtime::open()?;
    runtime.uninstall(&id)?;
    println!("removed {id}");
    Ok(())
}

fn parse_id(positional: &[String], command: &str) -> Result<ProjectId, Box<dyn Error>> {
    let raw = positional
        .first()
        .ok_or_else(|| format!("usage: lattice {command} <project>"))?;
    Ok(raw.parse()?)
}

fn parse_install_args(
    positional: &[String],
) -> Result<(&str, Option<semver::Version>), Box<dyn Error>> {
    let id = positional
        .first()
        .ok_or("usage: lattice install <project> [--version <version>]")?;

    let mut version = None;
    let mut index = 1;

    while index < positional.len() {
        match positional[index].as_str() {
            "--version" => {
                let raw = positional.get(index + 1).ok_or("--version needs a value")?;
                version = Some(raw.parse()?);
                index += 2;
            }
            other => return Err(format!("unexpected argument `{other}`").into()),
        }
    }

    Ok((id.as_str(), version))
}

fn print_help() {
    println!(
        "\
lattice {version} — launcher for your own open-source projects

USAGE:
    lattice [--registry <dir|url>] [--channel stable|beta|nightly] [--target os-arch] <command>

COMMANDS:
    list                 show projects in the registry
    show <project>       releases and artifacts of one project
    install <project>    download, verify, unpack and record a project
    update [<project>..] update installed projects (all when no arguments)
    rollback <project>   switch back to the previous version (and forward again)
    installed            what is already installed
    which <project>      path to the installed executable
    run <project> [..]   run the installed executable
    uninstall <project>  remove a project and its shim

ENVIRONMENT:
    LATTICE_REGISTRY       default registry directory or base URL
    LATTICE_PUBKEY         base64 ed25519 public key; enables signature checks

SETTINGS:
    the desktop app stores the registry source in settings.json next to
    installed.db; the CLI uses it when LATTICE_REGISTRY is not set

EXAMPLES:
    lattice --registry ../lattice-registry list
    lattice --registry ../lattice-registry install lyrix
    lattice update
    lattice rollback lyrix
    lattice run lyrix --help",
        version = env!("CARGO_PKG_VERSION")
    );
}
