//! Directories that no container may see: they would let a step control docker, and with it the
//! host, or read keys.

use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};

const SYSTEM_DIRS: [&str; 3] = ["/run", "/var/run", "/var/lib/docker"];
const HOME_DIRS: [&str; 7] =
    [".docker", ".colima", ".orbstack", ".ssh", ".gnupg", ".aws", "Library/Keychains"];
/// Where macOS shows /Users and /private a second time, without a symbolic link that could be resolved.
const MACOS_DATA_VOLUME: &str = "/System/Volumes/Data";

/// The private directory that a container with `source` could read, if there is one.
pub fn exposed_private_dir(source: &Path) -> Result<Option<PathBuf>> {
    let is_exposed = |private: &PathBuf| source.starts_with(private) || private.starts_with(source);
    Ok(private_dirs().into_iter().find(is_exposed))
}

fn private_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let home_dirs = home.iter().flat_map(|home| HOME_DIRS.map(|name| real_path(home).join(name)));
    let system_dirs = SYSTEM_DIRS.iter().map(|path| real_path(Path::new(path)));
    system_dirs.chain(home_dirs).flat_map(|path| [below_data_volume(&path), path]).collect()
}

/// macOS keeps /var behind a symbolic link. A path that does not exist needs no resolving.
fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

fn below_data_volume(path: &Path) -> PathBuf {
    Path::new(MACOS_DATA_VOLUME).join(path.strip_prefix("/").unwrap_or(path))
}
