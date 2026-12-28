// SPDX-License-Identifier: MIT

//! What the program at the start of an AppImage tells: the processor it is for, and what it
//! needs from the system to open its own file.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use super::UNPACK_VARIABLE;

const MACHINE_386: u16 = 3;
const MACHINE_ARM: u16 = 40;
const MACHINE_X86_64: u16 = 62;
const MACHINE_AARCH64: u16 = 183;
const MACHINE_RISCV: u16 = 243;
const PROGRAM_INTERPRETER: u32 = 3;
const MAX_PROGRAM_HEADERS: u64 = 64;
const MAX_PROGRAM_BYTES: u64 = 2 * 1024 * 1024;
const LIBRARY_FOLDERS: [&str; 6] = [
    "/lib64",
    "/usr/lib64",
    "/lib",
    "/usr/lib",
    "/usr/local/lib",
    "/run/current-system/sw/lib",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Header {
    /// Whether it carries the AppImage mark; some builders leave that out.
    pub(super) marked: bool,
    /// Whether it can unpack itself when told to.
    pub(super) unpacks: bool,
    machine: u16,
    wide: bool,
    /// Older AppImages load libfuse2 from the system; newer ones carry what they need.
    dynamic: bool,
}

impl Header {
    pub(super) fn read(path: &Path) -> Option<Self> {
        // Opening a pipe would wait for its other end.
        if !path.metadata().ok()?.is_file() {
            return None;
        }
        Self::parse(&mut File::open(path).ok()?)
    }

    pub(super) fn parse(file: &mut (impl Read + Seek)) -> Option<Self> {
        let mut bytes = [0u8; 64];
        file.read_exact(&mut bytes).ok()?;
        let little_endian = bytes[5] == 1;
        if bytes[..4] != *b"\x7fELF" || !little_endian {
            return None;
        }
        let wide = bytes[4] == 2;
        Some(Self {
            marked: matches!(&bytes[8..11], b"AI\x01" | b"AI\x02"),
            unpacks: names_unpacking(file).unwrap_or(false),
            machine: number(&bytes[18..20]) as u16,
            wide,
            dynamic: has_interpreter(file, &bytes, wide).unwrap_or(true),
        })
    }

    /// The processor it was made for, when `host` cannot run that.
    pub(super) fn foreign_processor(&self, host: &str) -> Option<&'static str> {
        let (name, hosts) = match self.machine {
            MACHINE_X86_64 => ("x86_64", &["x86_64"][..]),
            MACHINE_386 => ("i386", &["x86", "x86_64"][..]),
            MACHINE_AARCH64 => ("aarch64", &["aarch64"][..]),
            MACHINE_ARM => ("armhf", &["arm", "aarch64"][..]),
            MACHINE_RISCV => ("riscv64", &["riscv64"][..]),
            _ => return None,
        };
        (!hosts.contains(&host)).then_some(name)
    }

    /// Whether `system` has all the AppImage needs to open its own file.
    pub(super) fn mounts_itself(&self, system: &System) -> bool {
        if !system.fuse {
            return false;
        }
        if !self.dynamic {
            return system.fusermount3 || system.fusermount;
        }
        let native = self.wide == cfg!(target_pointer_width = "64");
        native && system.fusermount && system.libfuse2
    }
}

/// What this computer has for mounting an AppImage.
#[derive(Clone, Copy, Debug)]
pub(super) struct System {
    pub(super) fuse: bool,
    pub(super) fusermount: bool,
    pub(super) fusermount3: bool,
    pub(super) libfuse2: bool,
}

impl System {
    pub(super) fn current() -> Self {
        Self {
            fuse: Path::new("/dev/fuse").exists(),
            fusermount: is_command("fusermount"),
            fusermount3: is_command("fusermount3"),
            libfuse2: has_libfuse2(),
        }
    }
}

fn is_command(name: &str) -> bool {
    crate::host::find_program(name).is_some()
}

fn has_libfuse2() -> bool {
    let multiarch = format!("{}-linux-gnu", std::env::consts::ARCH);
    LIBRARY_FOLDERS.iter().any(|folder| {
        let folder = Path::new(folder);
        [folder.to_path_buf(), folder.join(&multiarch)]
            .iter()
            .any(|folder| crate::host::metadata(&folder.join("libfuse.so.2")).is_ok())
    })
}

fn has_interpreter(file: &mut (impl Read + Seek), bytes: &[u8; 64], wide: bool) -> Option<bool> {
    let (offset, size, count) = if wide {
        (&bytes[0x20..0x28], &bytes[0x36..0x38], &bytes[0x38..0x3a])
    } else {
        (&bytes[0x1c..0x20], &bytes[0x2a..0x2c], &bytes[0x2c..0x2e])
    };
    let (offset, size, count) = (number(offset), number(size), number(count));
    if size < 4 || count > MAX_PROGRAM_HEADERS {
        return None;
    }
    for index in 0..count {
        let at = offset.checked_add(index * size)?;
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut kind = [0u8; 4];
        file.read_exact(&mut kind).ok()?;
        if u32::from_le_bytes(kind) == PROGRAM_INTERPRETER {
            return Some(true);
        }
    }
    Some(false)
}

/// The compressed files that follow the program cannot contain the name by accident.
fn names_unpacking(file: &mut (impl Read + Seek)) -> Option<bool> {
    let name = UNPACK_VARIABLE.as_bytes();
    let mut program = Vec::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.take(MAX_PROGRAM_BYTES)
        .read_to_end(&mut program)
        .ok()?;
    Some(program.windows(name.len()).any(|window| window == name))
}

fn number(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |value, byte| (value << 8) | u64::from(*byte))
}

#[cfg(test)]
mod tests;
