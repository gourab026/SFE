// SPDX-License-Identifier: MIT

//! Turns the desktop entry inside an AppImage into one for the installed file. Only a fixed
//! set of keys is taken over, as the entry comes from a file nobody has checked.

use std::path::Path;

use crate::sandbox::appimage_launcher::AppImageLauncher;

const GROUP: &str = "Desktop Entry";
const PATH_KEY: &str = "X-SFE-AppImage";
const VERSION_KEY: &str = "X-AppImage-Version";
const COPIED_KEYS: [&str; 10] = [
    "Name",
    "GenericName",
    "Comment",
    "Keywords",
    "Categories",
    "MimeType",
    "StartupWMClass",
    "StartupNotify",
    "Terminal",
    VERSION_KEY,
];
const FALLBACK_ICON: &str = "application-x-executable";
const MAX_NAME_CHARS: usize = 80;

/// What an AppImage says about itself.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Details {
    pub name: String,
    pub version: Option<String>,
    /// A PNG.
    pub icon: Option<Vec<u8>>,
    /// The same for every version of one app.
    pub(super) id: String,
    /// Keys as they are written in the file, translations included.
    keys: Vec<(String, String)>,
    arguments: Vec<String>,
}

impl Details {
    pub(super) fn new(
        path: &Path,
        launcher: Option<&AppImageLauncher>,
        icon: Option<Vec<u8>>,
    ) -> Self {
        let mut details = launcher.and_then(Self::from_launcher).unwrap_or_else(|| {
            let name = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            Self {
                id: app_id(&name, ""),
                name,
                ..Self::default()
            }
        });
        details.icon = icon;
        details
    }

    fn from_launcher(launcher: &AppImageLauncher) -> Option<Self> {
        let file = glib::KeyFile::new();
        file.load_from_data(&launcher.contents, glib::KeyFileFlags::KEEP_TRANSLATIONS)
            .ok()?;
        let plain_name = file.string(GROUP, "Name").ok()?;
        let name = file
            .locale_string(GROUP, "Name", None)
            .map_or_else(|_| plain_name.to_string(), |name| name.to_string());
        let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        if name.is_empty() {
            return None;
        }
        let stem = launcher
            .file_name
            .strip_suffix(".desktop")
            .unwrap_or(&launcher.file_name);
        let version = file
            .string(GROUP, VERSION_KEY)
            .ok()
            .map(|version| version.trim().to_owned())
            .filter(|version| !version.is_empty());
        let mut keys = copied_keys(&file);
        if !keys.iter().any(|(key, _)| key == "StartupWMClass") {
            // Without it a window is matched by the name of the original launcher.
            keys.push(("StartupWMClass".into(), stem.to_owned()));
        }
        Some(Self {
            name,
            version,
            icon: None,
            id: app_id(&plain_name, stem),
            keys,
            arguments: file
                .string(GROUP, "Exec")
                .map(|exec| arguments(&exec))
                .unwrap_or_default(),
        })
    }

    /// The app's own arguments, such as Electron's `--no-sandbox`, for a start without files.
    pub(super) fn plain_arguments(&self) -> impl Iterator<Item = &String> {
        self.arguments
            .iter()
            .filter(|argument| !argument.contains('%'))
    }

    pub(super) fn needs_terminal(&self) -> bool {
        self.keys
            .iter()
            .any(|(key, value)| key == "Terminal" && value == "true")
    }

    pub(super) fn has_file_types(&self) -> bool {
        self.keys.iter().any(|(key, _)| key == "MimeType")
    }

    /// The desktop entry that starts the AppImage at `path`.
    pub(super) fn entry(&self, path: &str, icon: Option<&str>, variables: &[&str]) -> String {
        let file = glib::KeyFile::new();
        file.set_string(GROUP, "Type", "Application");
        if self.keys.is_empty() {
            file.set_string(GROUP, "Name", &self.name);
        }
        for (key, value) in &self.keys {
            file.set_value(GROUP, key, value);
        }
        let mut command = Vec::new();
        if !variables.is_empty() {
            command.push("env".to_owned());
            command.extend(variables.iter().map(|name| format!("{name}=1")));
        }
        command.push(quoted(path));
        command.extend(self.arguments.iter().map(|argument| {
            if argument.contains('%') {
                argument.clone()
            } else {
                quoted(argument)
            }
        }));
        file.set_string(GROUP, "Exec", &command.join(" "));
        // Hides the entry once the file is gone.
        file.set_string(GROUP, "TryExec", path);
        file.set_string(GROUP, "Icon", icon.unwrap_or(FALLBACK_ICON));
        file.set_string(GROUP, PATH_KEY, path);
        file.to_data().to_string()
    }
}

/// What an entry in the app menu starts.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Listed {
    pub(super) name: String,
    pub(super) program: String,
    /// Whether SFE wrote the entry.
    pub(super) own: bool,
}

/// Reads an entry that shows up in the app menu; `None` for one that stays hidden.
pub(super) fn read_entry(contents: &str) -> Option<Listed> {
    let file = glib::KeyFile::new();
    file.load_from_data(contents, glib::KeyFileFlags::KEEP_TRANSLATIONS)
        .ok()?;
    let is_set = |key| file.boolean(GROUP, key).unwrap_or(false);
    if is_set("NoDisplay") || is_set("Hidden") {
        return None;
    }
    let own = file.string(GROUP, PATH_KEY).ok();
    let program = match &own {
        Some(path) => path.to_string(),
        None => program(&file.string(GROUP, "Exec").ok()?)?,
    };
    Some(Listed {
        name: file.locale_string(GROUP, "Name", None).ok()?.to_string(),
        program,
        own: own.is_some(),
    })
}

fn copied_keys(file: &glib::KeyFile) -> Vec<(String, String)> {
    let Ok(keys) = file.keys(GROUP) else {
        return Vec::new();
    };
    keys.iter()
        .map(|key| key.to_string())
        .filter(|key| COPIED_KEYS.contains(&key.split('[').next().unwrap_or(key)))
        .filter_map(|key| {
            let value = file.value(GROUP, &key).ok()?.to_string();
            Some((key, value))
        })
        .collect()
}

/// The words of an `Exec` line from the program on.
fn command_words(exec: &str) -> Vec<String> {
    let mut words = glib::shell_parse_argv(exec)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|word| word.into_string().ok())
        .peekable();
    if words.next_if(|word| word == "env").is_some() {
        while words.next_if(|word| word.contains('=')).is_some() {}
    }
    words.collect()
}

fn program(exec: &str) -> Option<String> {
    let program = command_words(exec).into_iter().next()?;
    Some(program.replace("%%", "%"))
}

fn arguments(exec: &str) -> Vec<String> {
    command_words(exec)
        .into_iter()
        .skip(1)
        .filter(|word| !word.is_empty() && !word.chars().any(char::is_control))
        .filter(|word| !word.contains('%') || is_file_placeholder(word))
        .collect()
}

fn is_file_placeholder(word: &str) -> bool {
    matches!(word, "%f" | "%F" | "%u" | "%U")
}

/// One word of an `Exec` line, by the rules of the desktop entry specification.
fn quoted(word: &str) -> String {
    let word = word.replace('%', "%%");
    let plain = word
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"_-./=:@+,%".contains(&byte));
    if plain && !word.is_empty() {
        return word;
    }
    let mut result = String::from('"');
    for character in word.chars() {
        if matches!(character, '"' | '`' | '$' | '\\') {
            result.push('\\');
        }
        result.push(character);
    }
    result.push('"');
    result
}

fn app_id(name: &str, launcher: &str) -> String {
    let words: Vec<String> = name
        .to_ascii_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let slug: String = words.join("-").chars().take(40).collect();
    let digest = glib::compute_checksum_for_string(
        glib::ChecksumType::Sha256,
        &format!("{name}\n{launcher}"),
    )
    .map(|digest| digest.to_string())
    .unwrap_or_default();
    format!("{slug}-{}", digest.get(..8).unwrap_or_default())
}

#[cfg(test)]
mod tests;
