//! Settings that reach the host: a command to run, directories to show to the container, and how
//! much of the machine to use.
//!
//! They live in `.git/touchstone-ci/local.toml`, because git never writes there. The step file is
//! part of the repository, so a pull or a checkout could change it.

use crate::config::{check_range, read_bounded};
use crate::store::Store;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Component, Path, PathBuf};

const FILE_NAME: &str = "local.toml";
pub const JOBS_RANGE: RangeInclusive<usize> = 1..=64;
const NOTIFY_SECONDS_RANGE: RangeInclusive<u64> = 1..=300;

/// Would let a step control docker, and with it the host, or read keys.
const PRIVATE_SYSTEM_DIRS: [&str; 3] = ["/run", "/var/run", "/var/lib/docker"];
const PRIVATE_HOME_DIRS: [&str; 7] =
    [".docker", ".colima", ".orbstack", ".ssh", ".gnupg", ".aws", "Library/Keychains"];
/// Where macOS shows /Users and /private a second time, without a symbolic link that could be resolved.
const MACOS_DATA_VOLUME: &str = "/System/Volumes/Data";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalSettings {
    /// How many containers may run at once.
    pub jobs: Option<usize>,
    /// Delete older results after every run, so that this many are left.
    pub keep: Option<usize>,
    pub notify: Option<NotifySettings>,
    #[serde(default, rename = "cache")]
    pub caches: Vec<Cache>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotifySettings {
    pub run: String,
    #[serde(default = "default_notify_seconds")]
    pub timeout_seconds: u64,
}

fn default_notify_seconds() -> u64 {
    10
}

/// A host directory that steps can read but not change.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cache {
    pub source: PathBuf,
    pub target: PathBuf,
}

impl LocalSettings {
    /// A missing file means no settings.
    pub fn load(store: &Store) -> Result<Self> {
        let path = store.root().join(FILE_NAME);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = read_bounded(&path).with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("invalid local settings {}", path.display()))
    }

    fn parse(text: &str) -> Result<Self> {
        let mut settings: Self = toml::from_str(text)?;
        if let Some(notify) = &settings.notify {
            ensure!(!notify.run.trim().is_empty(), "`notify.run` is empty");
            ensure!(!notify.run.contains('\0'), "`notify.run` contains a NUL character");
            check_range("notify.timeout_seconds", notify.timeout_seconds, NOTIFY_SECONDS_RANGE)?;
        }
        if let Some(jobs) = settings.jobs {
            check_range("jobs", jobs, JOBS_RANGE)?;
        }
        ensure!(settings.keep != Some(0), "`keep` is 0, but at least one result has to stay");
        for cache in &mut settings.caches {
            check_target(&cache.target)?;
            cache.source = checked_source(&cache.source)?;
        }
        Ok(settings)
    }
}

/// Returns the path without symbolic links, so that the checked directory is the mounted one.
fn checked_source(source: &Path) -> Result<PathBuf> {
    ensure!(source.is_absolute(), "cache source {} is not an absolute path", source.display());
    let source = fs::canonicalize(source).with_context(|| format!("no cache source {}", source.display()))?;
    ensure!(source.is_dir(), "cache source {} is not a directory", source.display());
    check_mount_path(&source)?;
    for private in private_dirs() {
        if source.starts_with(&private) || private.starts_with(&source) {
            bail!("cache source {} would expose {}", source.display(), private.display());
        }
    }
    Ok(source)
}

fn private_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let home_dirs = home.iter().flat_map(|home| PRIVATE_HOME_DIRS.map(|name| real_path(home).join(name)));
    let system_dirs = PRIVATE_SYSTEM_DIRS.iter().map(|path| real_path(Path::new(path)));
    system_dirs.chain(home_dirs).flat_map(|path| [below_data_volume(&path), path]).collect()
}

/// macOS keeps /var behind a symbolic link. A path that does not exist needs no resolving.
fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

fn below_data_volume(path: &Path) -> PathBuf {
    Path::new(MACOS_DATA_VOLUME).join(path.strip_prefix("/").unwrap_or(path))
}

fn check_target(target: &Path) -> Result<()> {
    let shown = target.display();
    ensure!(target.is_absolute() && target != Path::new("/"), "cache target {shown} is not an absolute path");
    ensure!(
        !target.components().any(|part| part == Component::ParentDir),
        "cache target {shown} contains `..`"
    );
    ensure!(
        !target.starts_with(crate::docker::WORKSPACE),
        "cache target {shown} is inside the directory of the tested files"
    );
    check_mount_path(target)
}

/// `docker --mount` separates its options with commas and reads quotes.
fn check_mount_path(path: &Path) -> Result<()> {
    let text = path.to_str().with_context(|| format!("{} is not valid UTF-8", path.display()))?;
    let is_plain = !text.contains([',', '"']) && !text.chars().any(char::is_control);
    ensure!(is_plain, "cache path {text} contains a comma, a quote or a control character");
    Ok(())
}

#[cfg(test)]
mod tests;
