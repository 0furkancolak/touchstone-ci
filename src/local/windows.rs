//! Directories that no container may see: they would let a step control docker, and with it the
//! host, or read keys.

use crate::resolved_path;
use anyhow::{Context, Result, bail};
use std::path::{Component, Path, PathBuf, Prefix};

const HOME_DIRS: [&str; 9] = [
    ".docker",
    ".ssh",
    ".gnupg",
    ".aws",
    r"AppData\Local\Docker",
    // Saved passwords and the keys that protect them.
    r"AppData\Local\Microsoft",
    r"AppData\Roaming\Docker",
    r"AppData\Roaming\gnupg",
    r"AppData\Roaming\Microsoft",
];
/// A variable of the system and directories below its value.
const SYSTEM_DIRS: [(&str, &[&str]); 2] = [
    ("ProgramData", &["Docker", "DockerDesktop", "Microsoft", "ssh"]),
    ("SystemRoot", &[r"System32\config"]),
];

/// The private directory that a container with `source` could read, if there is one.
pub fn exposed_private_dir(source: &Path) -> Result<Option<PathBuf>> {
    let source = comparable(source);
    if !is_on_a_local_drive(&source) {
        // The network name of this computer leads to all of its drives.
        bail!("cache source {} is not on a drive with a letter", source.display());
    }
    let is_exposed = |private: &PathBuf| {
        let private = comparable(private);
        source.starts_with(&private) || private.starts_with(&source)
    };
    Ok(private_dirs()?.into_iter().find(is_exposed))
}

fn private_dirs() -> Result<Vec<PathBuf>> {
    let home = std::env::home_dir().context("the home directory is not known")?;
    let mut directories = below(&home, &HOME_DIRS);
    for (variable, names) in SYSTEM_DIRS {
        let parent = std::env::var_os(variable).with_context(|| format!("%{variable}% is not set"))?;
        directories.extend(below(Path::new(&parent), names));
    }
    Ok(directories)
}

fn below(parent: &Path, names: &[&str]) -> Vec<PathBuf> {
    let parent = resolved_path::resolve(parent).unwrap_or_else(|_| parent.to_owned());
    let real_path = |name: &&str| {
        let path = parent.join(name);
        resolved_path::resolve(&path).unwrap_or(path)
    };
    names.iter().map(real_path).collect()
}

fn is_on_a_local_drive(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => false,
    }
}

/// Windows does not tell upper and lower case apart, and only a long path keeps its prefix.
fn comparable(path: &Path) -> PathBuf {
    path.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase().into()
}
