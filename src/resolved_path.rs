//! Paths without links, in the form that other programs understand.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(all(test, windows))]
mod tests;

/// `path` has to exist.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let resolved = path.canonicalize()?;
    #[cfg(windows)]
    return Ok(without_verbatim_prefix(resolved));
    #[cfg(unix)]
    Ok(resolved)
}

/// Windows resolves `C:\a` to `\\?\C:\a`, which cmd and many other programs reject.
#[cfg(windows)]
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    use std::path::{Component, Prefix};

    /// Longer paths only work with the prefix.
    const MAX_CHARACTERS: usize = 259;

    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let start = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => format!("{}:", char::from(drive)).into(),
        Prefix::VerbatimUNC(server, share) => {
            let mut start = std::ffi::OsString::from(r"\\");
            start.push(server);
            start.push(r"\");
            start.push(share);
            start
        }
        _ => return path,
    };
    let mut plain = PathBuf::from(start);
    plain.push(components.as_path());
    if plain.as_os_str().len() > MAX_CHARACTERS { path } else { plain }
}
