//! Packs an exported commit for `docker cp`.
//!
//! `docker cp` can keep the numeric owner of a file, which on macOS is the user. In the container
//! root has no capabilities, so it could not write to files of another owner.

use anyhow::Result;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use tar::{Builder, Header, HeaderMode};

/// Writes a tar archive in which `source` is called `name` and everything belongs to root.
pub fn pack(source: &Path, name: &Path, target: &mut dyn Write) -> Result<()> {
    let mut archive = Builder::new(target);
    add(&mut archive, source, name)?;
    Ok(archive.into_inner()?.flush()?)
}

fn add(archive: &mut Builder<&mut dyn Write>, source: &Path, name: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    let mut header = Header::new_gnu();
    // This mode sets root as the owner, but also one fixed old time. Build tools compare times.
    header.set_metadata_in_mode(&metadata, HeaderMode::Deterministic);
    header.set_mtime(u64::try_from(metadata.mtime()).unwrap_or_default());
    if metadata.is_symlink() {
        return archive.append_link(&mut header, name, fs::read_link(source)?);
    }
    if metadata.is_file() {
        return archive.append_data(&mut header, name, File::open(source)?);
    }
    archive.append_data(&mut header, name, io::empty())?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        add(archive, &entry.path(), &name.join(entry.file_name()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
