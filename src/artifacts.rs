//! Copies files that a step produced to the host.
//!
//! The archive comes out of the container, so nothing in it is trusted: its size is limited while
//! it arrives, and only plain files and directories below the target are created from it.

use crate::container::{ContainerId, ContainerRunner};
use anyhow::{Context, Result, ensure};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

pub struct Collector<'a, R> {
    pub runner: &'a R,
    pub container: &'a ContainerId,
    /// Holds the archive while it is unpacked.
    pub scratch_file: PathBuf,
    pub target: PathBuf,
    pub remaining_bytes: u64,
}

impl<R: ContainerRunner> Collector<'_, R> {
    /// `path` is relative to the workspace and keeps its place below the target.
    pub fn collect(&mut self, path: &str) -> Result<()> {
        let mut archive =
            BoundedFile { file: File::create(&self.scratch_file)?, remaining: self.remaining_bytes };
        self.runner.copy_out(self.container, path, &mut archive)?;
        let parent = Path::new(path).parent().unwrap_or(Path::new(""));
        unpack(&self.scratch_file, &self.target.join(parent))?;
        self.remaining_bytes = archive.remaining;
        Ok(())
    }
}

fn unpack(archive: &Path, target: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(File::open(archive)?);
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        ensure!(is_plain_relative(&path), "the archive contains the unsafe path {}", path.display());
        let destination = target.join(path);
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&destination)?;
        } else if kind.is_file() {
            // Links and devices are left out: a link could point to any file of the host.
            write_file(&mut entry, &destination)?;
        }
    }
    Ok(())
}

fn write_file(content: &mut impl io::Read, destination: &Path) -> Result<()> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file =
        File::create(destination).with_context(|| format!("cannot write {}", destination.display()))?;
    io::copy(content, &mut file)?;
    Ok(())
}

/// Only names: no root, no `..`.
pub fn is_plain_relative(path: &Path) -> bool {
    path.components().next().is_some()
        && path.components().all(|component| matches!(component, Component::Normal(_)))
        && has_plain_names(path)
}

/// Every name is an ordinary one.
#[cfg(unix)]
fn has_plain_names(_path: &Path) -> bool {
    true
}

/// Linux allows names that mean something else on Windows: `a:b` is a hidden part of the file `a`,
/// `aux` is a device, and `a\b` is a file in a directory.
#[cfg(windows)]
fn has_plain_names(path: &Path) -> bool {
    path.to_str().is_some_and(|text| text.trim_end_matches('/').split('/').all(is_plain_name))
}

#[cfg(windows)]
fn is_plain_name(name: &str) -> bool {
    const SPECIAL_CHARACTERS: [char; 8] = ['\\', ':', '*', '?', '"', '<', '>', '|'];
    let has_special_character = name.contains(SPECIAL_CHARACTERS) || name.contains(char::is_control);
    !has_special_character && !name.ends_with([' ', '.']) && !is_device(name)
}

#[cfg(windows)]
fn is_device(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_lowercase();
    let port = stem.strip_prefix("com").or_else(|| stem.strip_prefix("lpt"));
    let is_port = port.is_some_and(|number| {
        let mut characters = number.chars();
        matches!(characters.next(), Some('0'..='9' | '¹' | '²' | '³')) && characters.next().is_none()
    });
    is_port || DEVICES.contains(&stem.as_str())
}

struct BoundedFile {
    file: File,
    remaining: u64,
}

impl Write for BoundedFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.remaining = self
            .remaining
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| io::Error::other("larger than `limits.artifacts_mb` allows"))?;
        self.file.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests;
