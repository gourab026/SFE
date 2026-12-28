// SPDX-License-Identifier: MIT

/// A type its first bytes identify.
#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    pub content_type: &'static str,
    /// The usual ending first. Empty for types that need none.
    pub endings: &'static [&'static str],
    pub program: bool,
}

const fn file(content_type: &'static str, endings: &'static [&'static str]) -> Kind {
    Kind {
        content_type,
        endings,
        program: false,
    }
}

const fn program(content_type: &'static str) -> Kind {
    Kind {
        content_type,
        endings: &[],
        program: true,
    }
}

static ELF: Kind = program("application/x-executable");
static WINDOWS: Kind = program("application/vnd.microsoft.portable-executable");

static ZIP: Kind = file(
    "application/zip",
    &[
        "zip", "jar", "apk", "cbz", "xpi", "docx", "docm", "dotx", "xlsx", "xlsm", "xltx", "pptx",
        "pptm", "potx", "ppsx", "odt", "ods", "odp", "odg", "epub", "kmz", "3mf", "whl", "sketch",
    ],
);
static WORD: Kind = file(
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    &["docx", "docm", "dotx", "zip"],
);
static SHEET: Kind = file(
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    &["xlsx", "xlsm", "xltx", "zip"],
);
static SLIDES: Kind = file(
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    &["pptx", "pptm", "potx", "ppsx", "zip"],
);
static EPUB: Kind = file("application/epub+zip", &["epub", "zip"]);
static ODT: Kind = file(
    "application/vnd.oasis.opendocument.text",
    &["odt", "ott", "zip"],
);
static ODS: Kind = file(
    "application/vnd.oasis.opendocument.spreadsheet",
    &["ods", "ots", "zip"],
);
static ODP: Kind = file(
    "application/vnd.oasis.opendocument.presentation",
    &["odp", "otp", "zip"],
);

static WEBP: Kind = file("image/webp", &["webp"]);
static WAV: Kind = file("audio/x-wav", &["wav"]);
static AVI: Kind = file("video/x-msvideo", &["avi"]);

static MP4: Kind = file("video/mp4", &["mp4", "m4v", "m4a", "m4b", "mov", "3gp"]);
static M4A: Kind = file("audio/mp4", &["m4a", "m4b", "mp4"]);
static MOV: Kind = file("video/quicktime", &["mov", "qt", "mp4"]);
static HEIC: Kind = file("image/heif", &["heic", "heif"]);
static AVIF: Kind = file("image/avif", &["avif"]);

static MATROSKA: Kind = file("video/x-matroska", &["mkv", "mka", "webm"]);
static WEBM: Kind = file("video/webm", &["webm", "mkv"]);

static PLAIN: [(&[u8], Kind); 14] = [
    (b"\x89PNG\r\n\x1a\n", file("image/png", &["png", "apng"])),
    (
        b"\xFF\xD8\xFF",
        file("image/jpeg", &["jpg", "jpeg", "jpe", "jfif", "mpo"]),
    ),
    (b"GIF87a", file("image/gif", &["gif"])),
    (b"GIF89a", file("image/gif", &["gif"])),
    // Illustrator files are PDFs inside.
    (b"%PDF-", file("application/pdf", &["pdf", "ai"])),
    (
        b"7z\xBC\xAF\x27\x1C",
        file("application/x-7z-compressed", &["7z", "cb7"]),
    ),
    (
        b"Rar!\x1A\x07",
        file("application/vnd.rar", &["rar", "cbr"]),
    ),
    (
        b"\x1F\x8B\x08",
        file("application/gzip", &["gz", "tgz", "svgz"]),
    ),
    (b"\xFD7zXZ\0", file("application/x-xz", &["xz", "txz"])),
    (
        b"\x28\xB5\x2F\xFD",
        file("application/zstd", &["zst", "tzst"]),
    ),
    (b"fLaC", file("audio/flac", &["flac"])),
    (
        b"OggS",
        file("audio/ogg", &["ogg", "oga", "ogv", "ogx", "opus", "spx"]),
    ),
    (b"ID3", file("audio/mpeg", &["mp3", "mp2"])),
    (b"{\\rtf", file("application/rtf", &["rtf", "doc"])),
];

pub(super) const PROGRAM_ENDINGS: &[&str] = &[
    "exe", "com", "scr", "pif", "bat", "cmd", "msi", "ps1", "vbs", "js", "jse", "wsf", "hta",
    "lnk", "jar", "sh", "bash", "run", "bin", "py", "pl", "desktop", "appimage", "deb", "rpm",
];

pub(super) const DOCUMENT_ENDINGS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "txt", "csv",
    "epub", "jpg", "jpeg", "png", "gif", "webp", "heic", "bmp", "mp3", "wav", "flac", "ogg", "mp4",
    "mov", "mkv", "avi", "webm", "zip", "rar", "7z",
];

pub(super) fn is_known_ending(ending: &str) -> bool {
    let grouped = [&ZIP, &WEBP, &WAV, &AVI, &MP4, &HEIC, &AVIF, &MATROSKA];
    grouped
        .into_iter()
        .chain(PLAIN.iter().map(|(_, kind)| kind))
        .any(|kind| kind.endings.contains(&ending))
}

pub fn kind_of_bytes(bytes: &[u8]) -> Option<&'static Kind> {
    if bytes.starts_with(b"\x7FELF") {
        return Some(&ELF);
    }
    if is_windows_program(bytes) {
        return Some(&WINDOWS);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return Some(inside_zip(bytes));
    }
    if bytes.starts_with(b"RIFF") {
        return match bytes.get(8..12)? {
            b"WEBP" => Some(&WEBP),
            b"WAVE" => Some(&WAV),
            b"AVI " => Some(&AVI),
            _ => None,
        };
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        return iso_media(bytes.get(8..12)?);
    }
    if bytes.starts_with(b"\x1A\x45\xDF\xA3") {
        return Some(if contains(bytes, b"webm") {
            &WEBM
        } else {
            &MATROSKA
        });
    }
    PLAIN
        .iter()
        .find(|(start, _)| bytes.starts_with(start))
        .map(|(_, kind)| kind)
}

/// Text can begin with "MZ" too, so the header it points to has to be there.
fn is_windows_program(bytes: &[u8]) -> bool {
    let Some(place) = bytes
        .starts_with(b"MZ")
        .then(|| bytes.get(0x3C..0x40))
        .flatten()
    else {
        return false;
    };
    let place = place
        .iter()
        .rev()
        .fold(0_usize, |place, byte| place << 8 | usize::from(*byte));
    bytes
        .get(place..)
        .is_some_and(|header| header.starts_with(b"PE\0\0"))
}

fn inside_zip(bytes: &[u8]) -> &'static Kind {
    // These formats store their own type, uncompressed, as the first item.
    if bytes.get(30..38) == Some(b"mimetype") {
        let declared = &bytes[38..];
        for kind in [&EPUB, &ODT, &ODS, &ODP] {
            if declared.starts_with(kind.content_type.as_bytes()) {
                return kind;
            }
        }
    }
    [
        (b"word/".as_slice(), &WORD),
        (b"xl/", &SHEET),
        (b"ppt/", &SLIDES),
    ]
    .into_iter()
    .find(|(folder, _)| contains(bytes, b"[Content_Types].xml") && contains(bytes, folder))
    .map_or(&ZIP, |(_, kind)| kind)
}

fn iso_media(brand: &[u8]) -> Option<&'static Kind> {
    match brand {
        b"heic" | b"heix" | b"hevc" | b"mif1" | b"msf1" => Some(&HEIC),
        b"avif" | b"avis" => Some(&AVIF),
        b"M4A " | b"M4B " => Some(&M4A),
        b"qt  " => Some(&MOV),
        b"isom" | b"iso2" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1" | b"M4V "
        | b"dash" | b"MSNV" => Some(&MP4),
        _ => None,
    }
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}
