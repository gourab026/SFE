// SPDX-License-Identifier: MIT

use super::{ActionRuntime, ExecutionMode};

const CONTEXT_API: &str = include_str!("../../../../../data/actions/context-api.txt");

pub struct ActionExample {
    /// The folder a ready-made action is saved in.
    pub id: &'static str,
    pub icon: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub requirements: &'static str,
    pub inputs: &'static str,
    pub extensions: &'static [&'static str],
    pub folders: bool,
    pub min_items: usize,
    /// It changes the selected files themselves instead of making new ones.
    pub changes_originals: bool,
    pub mode: ExecutionMode,
    source: ExampleSource,
}

enum ExampleSource {
    Python(&'static str),
    Bash(&'static str),
    Rename(&'static str),
}

impl ActionExample {
    pub fn runtime(&self) -> ActionRuntime {
        match self.source {
            ExampleSource::Bash(_) => ActionRuntime::Bash,
            _ => ActionRuntime::Python,
        }
    }

    pub fn script(&self) -> String {
        let body = match self.source {
            ExampleSource::Bash(source) => {
                return format!("#!/usr/bin/env bash\n# {}\n\n{source}", self.description);
            }
            ExampleSource::Python(source) => source.to_owned(),
            ExampleSource::Rename(source) => format!(
                "{source}\n{}",
                include_str!("../../../../../data/actions/rename-engine.py")
            ),
        };
        format!(
            "#!/usr/bin/env python3\n\"\"\"{}\n\n{}\"\"\"\n\n{}",
            self.description, CONTEXT_API, body,
        )
    }
}

pub const ACTION_EXAMPLES: &[ActionExample] = &[
    ActionExample {
        id: "log-paths",
        icon: "terminal",
        name: "Log selected paths",
        category: "Files",
        description: "A documented starter that logs paths and reports progress without changing files.",
        requirements: "Python 3 only; no extra packages",
        inputs: "Files and folders · Whole selection",
        extensions: &[],
        folders: true,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::WholeSelection,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/starter.py"
        )),
    },
    ActionExample {
        id: "batch-rename",
        icon: "pencil",
        name: "Batch rename",
        category: "Files",
        description: "Rename selected files with an editable naming function and numbered pattern. Existing names are never overwritten.",
        requirements: "Python 3 + Linux renameat2 support; no extra packages",
        inputs: "Regular files · Whole selection",
        extensions: &[],
        folders: false,
        min_items: 1,
        changes_originals: true,
        mode: ExecutionMode::WholeSelection,
        source: ExampleSource::Rename(include_str!(
            "../../../../../data/actions/examples/rename.py"
        )),
    },
    ActionExample {
        id: "lowercase-names",
        icon: "pencil",
        name: "Lowercase file names",
        category: "Files",
        description: "Rename regular files to lowercase with dashes instead of spaces. Existing names are never overwritten.",
        requirements: "Python 3 + Linux renameat2 support; no extra packages",
        inputs: "Regular files · Whole selection",
        extensions: &[],
        folders: false,
        min_items: 1,
        changes_originals: true,
        mode: ExecutionMode::WholeSelection,
        source: ExampleSource::Rename(include_str!(
            "../../../../../data/actions/examples/lowercase.py"
        )),
    },
    ActionExample {
        id: "count-lines",
        icon: "file-text",
        name: "Count lines",
        category: "Files",
        description: "Log per-file and total line counts for selected text files without modifying them.",
        requirements: "Bash + wc (coreutils); no Python required",
        inputs: "Text files · Whole selection",
        extensions: &[
            "txt", "md", "csv", "log", "json", "toml", "yaml", "yml", "py", "sh", "rs",
        ],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::WholeSelection,
        source: ExampleSource::Bash(include_str!(
            "../../../../../data/actions/examples/count-lines.sh"
        )),
    },
    ActionExample {
        id: "sha256-checksums",
        icon: "key",
        name: "SHA-256 checksums",
        category: "Files",
        description: "Write a .sha256 checksum beside each selected file. Existing checksum files are never replaced.",
        requirements: "Python 3 only; no extra packages",
        inputs: "Files · Per item",
        extensions: &[],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/checksums.py"
        )),
    },
    ActionExample {
        id: "identical-files",
        icon: "copy",
        name: "Find identical files",
        category: "Files",
        description: "List files with the same content in the selected files and folders. Nothing is changed or deleted.",
        requirements: "Python 3 only; no extra packages",
        inputs: "Files and folders · Whole selection",
        extensions: &[],
        folders: true,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::WholeSelection,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/identical.py"
        )),
    },
    ActionExample {
        id: "join-pdfs",
        icon: "plus",
        name: "Join PDF files",
        category: "Documents",
        description: "Join the selected PDF files into one new file, in the order they are listed.",
        requirements: "Python 3 + Poppler (pdfunite)",
        inputs: "PDF files · Whole selection",
        extensions: &["pdf"],
        folders: false,
        min_items: 2,
        changes_originals: false,
        mode: ExecutionMode::WholeSelection,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/join-pdfs.py"
        )),
    },
    ActionExample {
        id: "smaller-pdfs",
        icon: "file-archive",
        name: "Make PDF files smaller",
        category: "Documents",
        description: "Save a smaller copy of each PDF in a new folder beside it. Pictures lose some detail.",
        requirements: "Python 3 + Ghostscript",
        inputs: "PDF files · Per item",
        extensions: &["pdf"],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/smaller-pdf.py"
        )),
    },
    ActionExample {
        id: "pdf-text",
        icon: "file-text",
        name: "Save the text of PDF files",
        category: "Documents",
        description: "Save the text of each PDF as a text file in a new folder beside it.",
        requirements: "Python 3 + Poppler (pdftotext)",
        inputs: "PDF files · Per item",
        extensions: &["pdf"],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/pdf-text.py"
        )),
    },
    ActionExample {
        id: "documents-to-pdf",
        icon: "printer",
        name: "Convert documents to PDF",
        category: "Documents",
        description: "Save a PDF copy of each document in a new folder beside it.",
        requirements: "Python 3 + LibreOffice",
        inputs: "Office documents · Per item",
        extensions: &[
            "odt", "ods", "odp", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "rtf", "txt",
        ],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/document-pdf.py"
        )),
    },
    ActionExample {
        id: "images-to-webp",
        icon: "image",
        name: "Convert images to WebP",
        category: "Media",
        description: "Convert the first frame to WebP at quality 85 in a new folder beside each original.",
        requirements: "Python 3 + ImageMagick (magick or convert)",
        inputs: "Image files · Per item",
        extensions: &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!("../../../../../data/actions/examples/webp.py")),
    },
    ActionExample {
        id: "resize-images",
        icon: "image",
        name: "Resize images to 1024px",
        category: "Media",
        description: "Fit the first frame within 1024 x 1024 without enlarging it; save a PNG in a new folder.",
        requirements: "Python 3 + ImageMagick (magick or convert)",
        inputs: "Image files · Per item",
        extensions: &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!(
            "../../../../../data/actions/examples/resize.py"
        )),
    },
    ActionExample {
        id: "strip-exif",
        icon: "lock",
        name: "Strip EXIF metadata",
        category: "Media",
        description: "Remove writable metadata from photos in place, keeping each original in a new private backup folder.",
        requirements: "Bash + ExifTool + coreutils; no Python required",
        inputs: "Image files · Per item",
        extensions: &["jpg", "jpeg", "png", "tif", "tiff", "webp"],
        folders: false,
        min_items: 1,
        changes_originals: true,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Bash(include_str!(
            "../../../../../data/actions/examples/strip-exif.sh"
        )),
    },
    ActionExample {
        id: "videos-to-mp4",
        icon: "monitor",
        name: "Convert videos to MP4",
        category: "Media",
        description: "Create H.264/AAC MP4 copies in new folders beside the originals. Originals are kept.",
        requirements: "Python 3 + FFmpeg with libx264 and AAC encoders",
        inputs: "Video files · Per item",
        extensions: &["mp4", "mkv", "mov", "webm", "avi", "m4v"],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!("../../../../../data/actions/examples/mp4.py")),
    },
    ActionExample {
        id: "extract-mp3",
        icon: "play",
        name: "Extract MP3 audio",
        category: "Media",
        description: "Save the first audio stream as MP3 in a new folder beside each original.",
        requirements: "Python 3 + FFmpeg with the libmp3lame encoder",
        inputs: "Audio and video files · Per item",
        extensions: &[
            "mp4", "mkv", "mov", "webm", "avi", "m4v", "mp3", "wav", "flac", "ogg", "m4a", "aac",
        ],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!("../../../../../data/actions/examples/mp3.py")),
    },
    ActionExample {
        id: "video-to-gif",
        icon: "refresh",
        name: "Turn videos into GIFs",
        category: "Media",
        description: "Make a GIF from the first 15 seconds of each video, in a new folder beside it.",
        requirements: "Python 3 + FFmpeg",
        inputs: "Video files · Per item",
        extensions: &["mp4", "mkv", "mov", "webm", "avi", "m4v"],
        folders: false,
        min_items: 1,
        changes_originals: false,
        mode: ExecutionMode::PerItem,
        source: ExampleSource::Python(include_str!("../../../../../data/actions/examples/gif.py")),
    },
];

/// The recipes that do something useful as they are. The first one only documents the script API.
pub fn ready_made_actions() -> &'static [ActionExample] {
    &ACTION_EXAMPLES[1..]
}
