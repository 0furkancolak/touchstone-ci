use crate::report::{self, LiveOutput, NOTE_PREFIX};
use anyhow::{Context, Result};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

const LIMIT_REACHED: &str = "log limit reached, the rest of the output is not kept";

/// The log of one run. Step output beyond the limit is thrown away, touchstone-ci's own notes are kept.
pub struct RunLog {
    file: File,
    remaining: u64,
    truncated: bool,
    at_line_start: bool,
    live: Option<LiveOutput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepOutput {
    LogOnly,
    LogAndTerminal,
}

impl RunLog {
    pub fn create(path: &Path, output_limit: u64, output: StepOutput) -> Result<Self> {
        let file = File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
        let live = (output == StepOutput::LogAndTerminal).then(LiveOutput::default);
        Ok(Self { file, remaining: output_limit, truncated: false, at_line_start: true, live })
    }

    /// Always on a line of its own, also after output that does not end its last line.
    pub fn note(&mut self, text: &str) -> io::Result<()> {
        if let Some(live) = &mut self.live {
            live.finish_line();
        }
        if !self.at_line_start {
            writeln!(self.file)?;
            self.at_line_start = true;
        }
        writeln!(self.file, "{NOTE_PREFIX} {text}")
    }

    fn mark_truncated(&mut self) -> io::Result<()> {
        if self.truncated {
            return Ok(());
        }
        self.truncated = true;
        if let Some(live) = &mut self.live {
            live.finish_line();
            report::say(LIMIT_REACHED);
        }
        self.note(LIMIT_REACHED)
    }
}

impl Write for RunLog {
    /// Always accepts all bytes, because a refused write would block or kill the step.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let kept = bytes.len().min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
        self.file.write_all(&bytes[..kept])?;
        self.remaining -= kept as u64;
        if let Some(last) = bytes[..kept].last() {
            self.at_line_start = *last == b'\n';
        }
        if let Some(live) = &mut self.live {
            live.show(&bytes[..kept]);
        }
        if kept < bytes.len() {
            self.mark_truncated()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
