use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use super::TermEvent;

const PREFIX: &[u8] = b"\x1b]6973;";
const LIMIT: usize = 4 * 1024 * 1024;

pub(super) struct Capture {
    dir: PathBuf,
    pending: Vec<u8>,
    log: Option<File>,
    remaining: usize,
}

impl Capture {
    pub(super) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            pending: Vec::new(),
            log: None,
            remaining: 0,
        }
    }

    pub(super) fn push(&mut self, bytes: &[u8], mut notify: impl FnMut(TermEvent)) {
        self.pending.extend_from_slice(bytes);
        let pending = std::mem::take(&mut self.pending);
        let mut rest = pending.as_slice();
        while let Some(escape) = rest.iter().position(|byte| *byte == 27) {
            let (text, tail) = rest.split_at(escape);
            self.write(text);
            if tail.len() < PREFIX.len() && PREFIX.starts_with(tail) {
                self.pending.extend_from_slice(tail);
                return;
            }
            if let Some(marker) = tail.strip_prefix(PREFIX) {
                let end = marker
                    .iter()
                    .take(34)
                    .position(|byte| *byte == 7 || *byte == 27);
                let marker_end = match end {
                    Some(index) if marker[index] == 7 => Some((index, 1)),
                    Some(index) if marker.get(index + 1) == Some(&b'\\') => Some((index, 2)),
                    _ => None,
                };
                if let Some((index, terminator_length)) = marker_end {
                    if let Ok(id) = std::str::from_utf8(&marker[..index]) {
                        if id == "end" {
                            self.log = None;
                            notify(TermEvent::Run { id: None });
                            rest = &marker[index + terminator_length..];
                            continue;
                        }
                        if let Some(path) = crate::history::log_path(&self.dir, id) {
                            self.log = (|| {
                                fs::create_dir_all(&self.dir).ok()?;
                                File::create(&path).ok()
                            })();
                            self.remaining = LIMIT;
                            notify(TermEvent::Run {
                                id: Some(id.to_owned()),
                            });
                            rest = &marker[index + terminator_length..];
                            continue;
                        }
                    }
                } else if marker.len() <= 33 && (end.is_none() || end == Some(marker.len() - 1)) {
                    self.pending.extend_from_slice(tail);
                    return;
                }
            }
            self.write(&tail[..1]);
            rest = &tail[1..];
        }
        self.write(rest);
    }

    pub(super) fn finish(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        self.write(&pending);
    }

    fn write(&mut self, bytes: &[u8]) {
        let Some(log) = &mut self.log else { return };
        let length = bytes.len().min(self.remaining);
        if log.write_all(&bytes[..length]).is_err() {
            self.log = None;
        }
        self.remaining -= length;
    }
}
