//! Packs an exported commit for `docker cp`.
//!
//! `docker cp` can keep the numeric owner of a file, which on macOS is the user. In the container
//! root has no capabilities, so it could not write to files of another owner.

#[cfg(windows)]
use crate::git_modes::{GitModes, SpecialMode};
use anyhow::Result;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;
#[cfg(windows)]
use tar::EntryType;
use tar::{Builder, Header, HeaderMode};

#[cfg(windows)]
const EXECUTABLE_MODE: u32 = 0o755;

/// Writes a tar archive in which `source` is called `name` and everything belongs to root.
pub fn pack(source: &Path, name: &Path, target: &mut dyn Write) -> Result<()> {
    let mut packer = Packer {
        archive: Builder::new(target),
        #[cfg(windows)]
        modes: GitModes::of(source)?,
    };
    packer.add(source, name)?;
    Ok(packer.archive.into_inner()?.flush()?)
}

struct Packer<'a> {
    archive: Builder<&'a mut dyn Write>,
    #[cfg(windows)]
    modes: GitModes,
}

impl Packer<'_> {
    fn add(&mut self, source: &Path, name: &Path) -> io::Result<()> {
        let metadata = fs::symlink_metadata(source)?;
        let mut header = Header::new_gnu();
        // This mode sets root as the owner, but also one fixed old time. Build tools compare times.
        header.set_metadata_in_mode(&metadata, HeaderMode::Deterministic);
        let modified = metadata.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
        header.set_mtime(modified.as_secs());
        #[cfg(windows)]
        match self.modes.get(source) {
            Some(SpecialMode::Executable) => header.set_mode(EXECUTABLE_MODE),
            Some(SpecialMode::Link) => return self.add_exported_link(header, source, name),
            None => {}
        }
        if metadata.is_symlink() {
            return self.archive.append_link(&mut header, name, fs::read_link(source)?);
        }
        if metadata.is_file() {
            return self.archive.append_data(&mut header, name, File::open(source)?);
        }
        self.archive.append_data(&mut header, name, io::empty())?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            self.add(&entry.path(), &name.join(entry.file_name()))?;
        }
        Ok(())
    }

    /// The exported file contains the target of the link.
    #[cfg(windows)]
    fn add_exported_link(&mut self, mut header: Header, source: &Path, name: &Path) -> io::Result<()> {
        header.set_entry_type(EntryType::Symlink);
        header.set_mode(EXECUTABLE_MODE);
        header.set_size(0);
        self.archive.append_link(&mut header, name, fs::read_to_string(source)?)
    }
}

#[cfg(test)]
mod tests;
