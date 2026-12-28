// SPDX-License-Identifier: MIT

//! Reads one file's diff and builds the content that has only some of its lines.
//!
//! `git apply` cannot do this around a missing final line break, so the content is
//! put together here and stored as it is.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineKind {
    Same,
    Removed,
    Added,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiffLine {
    pub kind: LineKind,
    /// With its line break, which the last line of a file can lack.
    pub text: Vec<u8>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Hunk {
    /// How many lines of the old content come before it.
    pub before: usize,
    pub lines: Vec<DiffLine>,
    /// The line Git names the place by, such as the start of a function.
    pub section: String,
}

/// The changes of one file. Removed and added lines are numbered from 0 through all
/// hunks; those numbers choose lines.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Diff {
    pub hunks: Vec<Hunk>,
    /// Has no lines to show or choose.
    pub binary: bool,
    /// What Git printed, to notice that the file changed since.
    pub(super) seen: Vec<u8>,
}

impl Diff {
    pub(super) fn read(output: Vec<u8>) -> Self {
        let mut hunks: Vec<Hunk> = Vec::new();
        let mut binary = false;
        let (mut old, mut new) = (0, 0);
        for line in output.split_inclusive(|byte| *byte == b'\n') {
            let (mark, text) = line.split_at(1);
            let kind = match mark {
                b"\\" => {
                    drop_line_break(&mut hunks);
                    continue;
                }
                b" " => LineKind::Same,
                b"-" => LineKind::Removed,
                _ => LineKind::Added,
            };
            if old > 0 || new > 0 {
                old -= usize::from(kind != LineKind::Added).min(old);
                new -= usize::from(kind != LineKind::Removed).min(new);
                if let Some(hunk) = hunks.last_mut() {
                    let text = text.to_vec();
                    hunk.lines.push(DiffLine { kind, text });
                }
            } else if let Some(header) = Header::read(line) {
                (old, new) = (header.old, header.new);
                hunks.push(Hunk {
                    before: header.before,
                    lines: Vec::new(),
                    section: header.section,
                });
            } else {
                binary |= line.starts_with(b"Binary files ");
            }
        }
        Self {
            hunks,
            binary,
            seen: output,
        }
    }

    /// Whether both show the same changes, however Git was asked for them.
    pub fn has_lines_of(&self, other: &Self) -> bool {
        self.binary == other.binary && self.hunks == other.hunks
    }

    /// How many lines can be chosen.
    pub fn choices(&self) -> usize {
        let lines = self.hunks.iter().flat_map(|hunk| &hunk.lines);
        lines.filter(|line| line.kind != LineKind::Same).count()
    }

    /// `old` with only the changes whose number `applied` accepts. `None` when the
    /// diff does not belong to `old`.
    pub(super) fn build(&self, old: &[u8], applied: impl Fn(usize) -> bool) -> Option<Vec<u8>> {
        let source: Vec<&[u8]> = old.split_inclusive(|byte| *byte == b'\n').collect();
        let mut result: Vec<&[u8]> = Vec::new();
        let (mut at, mut number) = (0, 0);
        for hunk in &self.hunks {
            result.extend(source.get(at..hunk.before)?);
            at = hunk.before;
            for line in &hunk.lines {
                let stays = match line.kind {
                    LineKind::Same => true,
                    LineKind::Removed => !applied(number),
                    LineKind::Added => applied(number),
                };
                number += usize::from(line.kind != LineKind::Same);
                if line.kind != LineKind::Added {
                    if *source.get(at)? != line.text {
                        return None;
                    }
                    at += 1;
                }
                if stays {
                    result.push(&line.text);
                }
            }
        }
        result.extend(source.get(at..)?);
        Some(join(&result))
    }
}

/// A line that was the last one may now stand before others.
fn join(lines: &[&[u8]]) -> Vec<u8> {
    let mut content = Vec::with_capacity(lines.iter().map(|line| line.len() + 1).sum());
    for line in lines {
        if content.last().is_some_and(|byte| *byte != b'\n') {
            content.push(b'\n');
        }
        content.extend_from_slice(line);
    }
    content
}

fn drop_line_break(hunks: &mut [Hunk]) {
    if let Some(line) = hunks.last_mut().and_then(|hunk| hunk.lines.last_mut()) {
        line.text.pop_if(|byte| *byte == b'\n');
    }
}

struct Header {
    before: usize,
    old: usize,
    new: usize,
    section: String,
}

impl Header {
    /// Reads `@@ -1,4 +1,5 @@`, where a count of 1 is left out.
    fn read(line: &[u8]) -> Option<Self> {
        let ranges = line.strip_prefix(b"@@ -")?;
        let end = ranges.windows(3).position(|part| part == b" @@")?;
        let (old, new) = std::str::from_utf8(&ranges[..end]).ok()?.split_once(" +")?;
        let range = |text: &str| -> Option<(usize, usize)> {
            let (start, count) = text.split_once(',').unwrap_or((text, "1"));
            Some((start.parse().ok()?, count.parse().ok()?))
        };
        let ((start, old), (_, new)) = (range(old)?, range(new)?);
        Some(Self {
            // An empty range names the line before it.
            before: if old == 0 {
                start
            } else {
                start.checked_sub(1)?
            },
            old,
            new,
            section: String::from_utf8_lossy(&ranges[end + 3..])
                .trim()
                .to_owned(),
        })
    }
}
