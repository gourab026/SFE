// SPDX-License-Identifier: MIT

//! Every program that uses an item, for the user to close.

use super::*;

const LONGEST_SEARCH: Duration = Duration::from_secs(4);
const FILES_NAMED: usize = 3;

/// A program and some of what it has open.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProgramUse {
    pub name: String,
    pub files: Vec<PathBuf>,
    pub more_files: usize,
}

/// The programs of this user that have `path`, or something inside it, open or as
/// their working folder. The kernel hides what other users' programs use.
pub fn programs_using(path: &Path) -> Vec<ProgramUse> {
    let Ok(path) = std::fs::canonicalize(path) else {
        return Vec::new();
    };
    let deadline = Instant::now() + LONGEST_SEARCH;
    let mut found: Vec<ProgramUse> = Vec::new();
    for pid in processes() {
        if Instant::now() > deadline {
            break;
        }
        let files = used_by(pid, &path);
        if files.is_empty() {
            continue;
        }
        let name = match holder(pid) {
            Some(Holder::Strata) => "SFE".to_owned(),
            Some(Holder::Program(name)) => name,
            None => continue,
        };
        match found.iter_mut().find(|program| program.name == name) {
            Some(program) => program.add(files),
            None => {
                let mut program = ProgramUse {
                    name,
                    files: Vec::new(),
                    more_files: 0,
                };
                program.add(files);
                found.push(program);
            }
        }
    }
    found.sort_by_key(|program| program.name.to_lowercase());
    found
}

impl ProgramUse {
    fn add(&mut self, files: Vec<PathBuf>) {
        for file in files {
            if self.files.contains(&file) {
                continue;
            }
            if self.files.len() < FILES_NAMED {
                self.files.push(file);
            } else {
                self.more_files += 1;
            }
        }
    }
}

fn used_by(pid: u32, path: &Path) -> Vec<PathBuf> {
    let own = |name: &str| std::fs::read_link(format!("/proc/{pid}/{name}")).ok();
    let mut files: Vec<PathBuf> = [own("cwd"), own("exe")].into_iter().flatten().collect();
    if let Ok(open) = std::fs::read_dir(format!("/proc/{pid}/fd")) {
        files.extend(
            open.flatten()
                .filter_map(|file| std::fs::read_link(file.path()).ok()),
        );
    }
    if let Ok(maps) = std::fs::read_to_string(format!("/proc/{pid}/maps")) {
        files.extend(maps.lines().filter_map(mapped_file));
    }
    files.retain(|file| file.starts_with(path));
    files.sort();
    files.dedup();
    files
}

fn mapped_file(line: &str) -> Option<PathBuf> {
    let path = line.splitn(6, ' ').nth(5)?.trim_start();
    path.starts_with('/').then(|| PathBuf::from(path))
}
