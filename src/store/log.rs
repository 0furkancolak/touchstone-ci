use anyhow::{Context, Result};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// The log of one run. Step output beyond the limit is thrown away, touchstone-ci's own notes are kept.
pub struct RunLog {
    file: File,
    remaining: u64,
    truncated: bool,
}

impl RunLog {
    pub fn create(path: &Path, output_limit: u64) -> Result<Self> {
        let file = File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
        Ok(Self { file, remaining: output_limit, truncated: false })
    }

    pub fn note(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.file, "[touchstone-ci] {text}")
    }

    fn mark_truncated(&mut self) -> io::Result<()> {
        if self.truncated {
            return Ok(());
        }
        self.truncated = true;
        writeln!(self.file)?;
        self.note("log limit reached, the rest of the output is not kept")
    }
}

impl Write for RunLog {
    /// Always accepts all bytes, because a refused write would block or kill the step.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let kept = bytes.len().min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
        self.file.write_all(&bytes[..kept])?;
        self.remaining -= kept as u64;
        if kept < bytes.len() {
            self.mark_truncated()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
