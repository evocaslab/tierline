//! Show what a command writes to its log, line by line with a prefix, while it runs.
//!
//! The command writes into a file rather than a pipe: a process it leaves behind cannot hold the run open.

use std::fs::File;
use std::io::Read as _;
use std::path::PathBuf;

use crate::output;

/// Where the output of one command goes.
#[derive(Debug, Clone)]
pub(crate) struct Capture {
    pub log: PathBuf,
    pub prefix: String,
}

/// The log of a running command and what of it is shown.
pub(crate) struct Tail {
    file: File,
    prefix: String,
    /// The start of a line that has no end yet.
    rest: Vec<u8>,
}

impl Capture {
    /// Make the log: the file the command writes to, and the reader of it.
    pub(crate) fn open(&self) -> std::io::Result<(File, Tail)> {
        let log = File::create(&self.log)?;
        let tail = Tail {
            file: File::open(&self.log)?,
            prefix: self.prefix.clone(),
            rest: Vec::new(),
        };
        Ok((log, tail))
    }
}

impl Tail {
    /// Print the whole lines written since the last look, and with `end` what is left.
    pub(crate) fn show(&mut self, end: bool) {
        // what cannot be read now is read at the next look; the log keeps it
        let _partly = self.file.read_to_end(&mut self.rest).is_err();
        let whole = if end {
            self.rest.len()
        } else {
            self.rest
                .iter()
                .rposition(|&byte| byte == b'\n')
                .map_or(0, |at| at + 1)
        };
        let shown: Vec<u8> = self.rest.drain(..whole).collect();
        for line in String::from_utf8_lossy(&shown).lines() {
            output::line(&format!("{}{line}", self.prefix));
        }
    }
}
