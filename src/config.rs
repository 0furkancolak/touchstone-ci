//! Reads and checks the step file.

use crate::artifacts::is_plain_relative;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::fs::File;
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::Path;
use std::time::Duration;

pub const FILE_NAME: &str = "touchstone-ci.toml";

const MAX_FILE_BYTES: u64 = 64 * 1024;
const BYTES_PER_MB: u64 = 1024 * 1024;
pub const MAX_IMAGES: usize = 16;
const MAX_STEPS: usize = 100;
const MAX_NAME_CHARS: usize = 100;

/// Docker refuses containers with less than 6 MB.
const MEMORY_MB_RANGE: RangeInclusive<u64> = 6..=1024 * 1024;
const CPUS_RANGE: RangeInclusive<f64> = 0.01..=1024.0;
/// The container's own two processes and the step's shell need some room.
const PROCESSES_RANGE: RangeInclusive<u64> = 8..=100_000;
const STEP_SECONDS_RANGE: RangeInclusive<u64> = 1..=24 * 60 * 60;
const ARTIFACTS_MB_RANGE: RangeInclusive<u64> = 1..=1024;
const DISK_MB_RANGE: RangeInclusive<u64> = 1..=1024 * 1024;
const LOG_MB_RANGE: RangeInclusive<u64> = 1..=1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Shorthand for one image, moved to `images` while parsing.
    image: Option<String>,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub network: Network,
    #[serde(default)]
    pub limits: Limits,
    pub steps: Vec<Step>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    #[default]
    None,
    Bridge,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub memory_mb: u64,
    pub cpus: f64,
    pub processes: u64,
    pub step_seconds: u64,
    pub log_mb: u64,
    pub artifacts_mb: u64,
    /// What a container may write, the tested files included. Not limited if missing.
    pub disk_mb: Option<u64>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory_mb: 1024,
            cpus: 1.0,
            processes: 256,
            step_seconds: 600,
            log_mb: 10,
            artifacts_mb: 50,
            disk_mb: None,
        }
    }
}

impl Limits {
    pub fn step_timeout(&self) -> Duration {
        Duration::from_secs(self.step_seconds)
    }

    pub fn log_bytes(&self) -> u64 {
        self.log_mb * BYTES_PER_MB
    }

    pub fn artifact_bytes(&self) -> u64 {
        self.artifacts_mb * BYTES_PER_MB
    }

    pub fn disk_bytes(&self) -> Option<u64> {
        self.disk_mb.map(|megabytes| megabytes * BYTES_PER_MB)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub run: String,
    #[serde(default)]
    pub when: When,
    /// Run only if the commit changed one of these files or directories.
    #[serde(default)]
    pub changed: Vec<String>,
    /// Files or directories to keep after the step.
    #[serde(default)]
    pub artifacts: Vec<String>,
}

/// Compares with the result of the steps before.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Success,
    Failure,
    Always,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = read_bounded(path).with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("invalid step file {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        reject_host_settings(text)?;
        let mut config: Self = toml::from_str(text)?;
        if let Some(image) = config.image.take() {
            ensure!(config.images.is_empty(), "give either `image` or `images`, not both");
            config.images.push(image);
        }
        check_images(&config.images)?;
        check_limits(&config.limits)?;
        check_steps(&config.steps)?;
        Ok(config)
    }
}

pub fn read_bounded(path: &Path) -> Result<String> {
    let mut text = String::new();
    File::open(path)?.take(MAX_FILE_BYTES + 1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= MAX_FILE_BYTES, "file is larger than {MAX_FILE_BYTES} bytes");
    Ok(text)
}

/// A plain "unknown field" would not say where these belong.
fn reject_host_settings(text: &str) -> Result<()> {
    let table: toml::Table = toml::from_str(text)?;
    for name in ["notify", "cache"] {
        ensure!(
            !table.contains_key(name),
            "`{name}` reaches the host, so it belongs in .git/touchstone-ci/local.toml, which no commit can change"
        );
    }
    Ok(())
}

fn check_images(images: &[String]) -> Result<()> {
    ensure!(!images.is_empty(), "`image` or `images` is needed");
    ensure!(images.len() <= MAX_IMAGES, "more than {MAX_IMAGES} images");
    for (position, image) in images.iter().enumerate() {
        check_image(image)?;
        ensure!(!images[..position].contains(image), "the image {image} is listed twice");
    }
    Ok(())
}

fn check_image(image: &str) -> Result<()> {
    // A leading dash would be read as an option by the docker command.
    ensure!(!image.is_empty() && !image.starts_with('-'), "`image` is not an image name");
    ensure!(image.chars().all(|c| c.is_ascii_graphic()), "`image` contains spaces or unusual characters");
    Ok(())
}

fn check_limits(limits: &Limits) -> Result<()> {
    check_range("limits.memory_mb", limits.memory_mb, MEMORY_MB_RANGE)?;
    check_range("limits.cpus", limits.cpus, CPUS_RANGE)?;
    check_range("limits.processes", limits.processes, PROCESSES_RANGE)?;
    check_range("limits.step_seconds", limits.step_seconds, STEP_SECONDS_RANGE)?;
    check_range("limits.log_mb", limits.log_mb, LOG_MB_RANGE)?;
    check_range("limits.artifacts_mb", limits.artifacts_mb, ARTIFACTS_MB_RANGE)?;
    limits.disk_mb.map_or(Ok(()), |disk_mb| check_range("limits.disk_mb", disk_mb, DISK_MB_RANGE))
}

pub fn check_range<T: PartialOrd + std::fmt::Display>(
    name: &str,
    value: T,
    range: RangeInclusive<T>,
) -> Result<()> {
    ensure!(
        range.contains(&value),
        "`{name}` is {value}, but it must be between {} and {}",
        range.start(),
        range.end()
    );
    Ok(())
}

fn check_steps(steps: &[Step]) -> Result<()> {
    ensure!(!steps.is_empty(), "at least one step is needed");
    ensure!(steps.len() <= MAX_STEPS, "more than {MAX_STEPS} steps");
    for step in steps {
        ensure!(!step.name.trim().is_empty(), "a step has an empty `name`");
        ensure!(step.name.chars().count() <= MAX_NAME_CHARS, "a step name is longer than {MAX_NAME_CHARS}");
        ensure!(!step.name.chars().any(char::is_control), "a step name contains control characters");
        ensure!(!step.run.trim().is_empty(), "step `{}` has an empty `run`", step.name);
        ensure!(!step.run.contains('\0'), "step `{}` contains a NUL character", step.name);
        for path in step.changed.iter().chain(&step.artifacts) {
            check_workspace_path(path).with_context(|| format!("step `{}`", step.name))?;
        }
    }
    Ok(())
}

fn check_workspace_path(path: &str) -> Result<()> {
    #[cfg(windows)]
    ensure!(!path.contains('\\'), "`{path}` has to be written with `/`, as in the container");
    let is_safe = is_plain_relative(Path::new(path)) && !path.contains(char::is_control);
    ensure!(is_safe, "`{path}` is not a relative path below the repository");
    Ok(())
}

#[cfg(test)]
mod tests;
