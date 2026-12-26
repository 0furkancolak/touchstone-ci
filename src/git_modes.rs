//! What git knows about a file and Windows cannot keep: that it is executable or a symbolic link.
//!
//! The export writes both down next to the exported files, and the upload to the container reads
//! them from there.

use crate::process::{self, Supervision};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

/// With this setting git writes a link as a plain file that contains the target.
pub const LINKS_AS_FILES: &str = "core.symlinks=false";
/// The arguments of a git command whose output is the listing.
pub const LISTING_ARGUMENTS: [&str; 3] = ["ls-files", "--stage", "-z"];

const EXECUTABLE: &str = "100755";
const LINK: &str = "120000";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialMode {
    Executable,
    Link,
}

/// The files that are not plain.
pub struct GitModes(HashMap<PathBuf, SpecialMode>);

impl GitModes {
    pub fn of(source: &Path) -> Result<Self> {
        let path = listing_path(source);
        let listing = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let entries = listing.split(|byte| *byte == 0).filter_map(|entry| parse(source, entry));
        Ok(Self(entries.collect()))
    }

    pub fn get(&self, file: &Path) -> Option<SpecialMode> {
        self.0.get(file).copied()
    }
}

/// `list` is a git command with [`LISTING_ARGUMENTS`] that uses the index of the exported commit.
pub fn write_listing(list: Command, source: &Path, supervision: &Supervision) -> Result<()> {
    let path = listing_path(source);
    let mut file = File::create(&path).with_context(|| format!("cannot create {}", path.display()))?;
    process::run_to_writer(list, supervision, &mut file)
}

fn listing_path(source: &Path) -> PathBuf {
    let mut name = source.file_name().unwrap_or(OsStr::new("")).to_owned();
    name.push(".modes");
    source.with_file_name(name)
}

/// An entry is `<mode> <object> <stage>`, a tab and the path.
fn parse(source: &Path, entry: &[u8]) -> Option<(PathBuf, SpecialMode)> {
    let (facts, name) = std::str::from_utf8(entry).ok()?.split_once('\t')?;
    let mode = match facts.split(' ').next()? {
        EXECUTABLE => SpecialMode::Executable,
        LINK => SpecialMode::Link,
        _ => return None,
    };
    Some((source.join(name), mode))
}
