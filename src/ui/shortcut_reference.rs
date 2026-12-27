// SPDX-License-Identifier: MIT

use gtk::{gdk::ModifierType as Modifiers, prelude::*};

use super::{
    browser_modes::BrowserMode,
    keys::{
        self, Binding, Keys,
        Keys::{Any, Chord, Mixed, One},
        bindings::*,
        shown,
    },
};

mod rows;
use rows::*;

#[cfg(test)]
pub(super) mod tests;

pub(crate) const EXPERIMENTAL_LABEL: &str = "(experimental feature, under active development)";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ReferenceScope {
    pub mode: BrowserMode,
    pub chooser: Option<ChooserScope>,
}

impl ReferenceScope {
    pub(crate) fn window(mode: BrowserMode) -> Self {
        Self {
            mode,
            chooser: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ChooserScope {
    pub request: ChooserRequest,
    pub multiple: bool,
    pub confined: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChooserRequest {
    Files,
    Folders,
    SaveFile,
    SaveFiles,
}

/// Lowercase, with the `−` and the `–` of digit ranges that labels show read
/// as a typed `-`.
pub(crate) fn search_folded(text: &str) -> String {
    text.to_lowercase().replace(['\u{2212}', '\u{2013}'], "-")
}

pub(crate) struct ReferenceSection {
    pub title: &'static str,
    pub rows: Vec<Shortcut>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Shortcut {
    pub keys: Keys,
    /// A translatable template that places `%{keys}` in context.
    pub context: Option<&'static str>,
    pub action: &'static str,
    /// What the action's own `%{keys}` names.
    pub mention: Option<Mention>,
    /// The action's own `%{number}`.
    pub number: Option<usize>,
}

/// Keys named inside action text or beside a chord step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mention {
    Keys(Keys),
    /// Modifiers held with the keys, such as the **Shift** that reverses a sort.
    Held(Modifiers),
}

impl Mention {
    pub(crate) fn label(self) -> String {
        self.label_in(&rust_i18n::locale())
    }

    fn label_in(self, locale: &str) -> String {
        match self {
            Self::Keys(keys) => keys::label_in(locale, &keys),
            Self::Held(modifiers) => keys::modifiers_label_in(locale, modifiers),
        }
    }
}

impl Shortcut {
    pub(crate) fn key_text(&self) -> String {
        let keys = keys::label(&self.keys);
        let Some(context) = self.context else {
            return keys;
        };
        use super::tenxer_mode::Prompt;
        rust_i18n::t!(
            context,
            keys = keys,
            go = Prompt::Go.label(),
            move_to = Prompt::MoveTo.label(),
            copy_to = Prompt::CopyTo.label(),
            jump = Prompt::Jump.label(),
            recent = Prompt::Recent.label()
        )
        .into_owned()
    }

    pub(crate) fn action_text(&self) -> String {
        self.action_in(&rust_i18n::locale())
    }

    /// Matches keys and actions in the interface language or English. `query`
    /// is already `search_folded`.
    pub(crate) fn matches(&self, query: &str) -> bool {
        let found = |text: String| search_folded(&text).contains(query);
        query.is_empty()
            || found(keys::search_text(&self.keys))
            || found(self.key_text())
            || found(self.action_text())
            || found(self.action_in("en"))
    }

    fn action_in(&self, locale: &str) -> String {
        match self.mention {
            Some(mention) => rust_i18n::t!(
                self.action,
                locale = locale,
                keys = mention.label_in(locale)
            )
            .into_owned(),
            None => match self.number {
                Some(number) => {
                    rust_i18n::t!(self.action, locale = locale, number = number).into_owned()
                }
                None => rust_i18n::t!(self.action, locale = locale).into_owned(),
            },
        }
    }

    const fn mentioning(self, mention: Mention) -> Self {
        Self {
            mention: Some(mention),
            ..self
        }
    }
}

const fn row(keys: Keys, action: &'static str) -> Shortcut {
    Shortcut {
        keys,
        context: None,
        action,
        mention: None,
        number: None,
    }
}

const fn within(context: &'static str, keys: Keys, action: &'static str) -> Shortcut {
    Shortcut {
        context: Some(context),
        ..row(keys, action)
    }
}

/// `message` with its `%{keys}` filled in, or its keyless form while
/// nothing in `keys` is bound.
pub(crate) fn with_keys(message: &str, keys: Keys) -> String {
    let label = keys::label(&keys);
    if label.is_empty()
        && let Some((_, keyless)) = KEYLESS.iter().find(|(keyed, _)| *keyed == message)
    {
        return if keyless.is_empty() {
            String::new()
        } else {
            crate::i18n::tr(keyless)
        };
    }
    rust_i18n::t!(message, keys = label).into_owned()
}

/// What a message that names keys says once they are unbound; empty hides it.
const KEYLESS: &[(&str, &str)] = &[
    ("Back (%{keys})", "Back"),
    ("Cancel (%{keys})", "Cancel"),
    ("Cancel file selection (%{keys})", "Cancel file selection"),
    ("Close tab (%{keys})", "Close tab"),
    ("Compact sidebar (%{keys})", "Compact sidebar"),
    ("Decrease text size (%{keys})", "Decrease text size"),
    ("Filter icons (%{keys})", "Filter icons"),
    ("Filter list (%{keys})", "Filter list"),
    ("Filter this pane (%{keys})", "Filter this pane"),
    ("Forward (%{keys})", "Forward"),
    ("Hide sidebar (%{keys})", "Hide sidebar"),
    ("Increase text size (%{keys})", "Increase text size"),
    ("Location (%{keys})", "Location"),
    ("Mute/unmute (%{keys})", "Mute / unmute"),
    ("Navigate (%{keys})", "Navigate"),
    ("New Folder (%{keys})", "New Folder"),
    ("New tab (%{keys})", "New tab"),
    ("Next audio file (%{keys})", "Next audio file"),
    ("Next video (%{keys})", "Next video"),
    ("Parent folder (%{keys})", "Go to the parent folder"),
    ("Play/Pause (%{keys})", "Play / pause"),
    ("Previous audio file (%{keys})", "Previous audio file"),
    ("Previous video (%{keys})", "Previous video"),
    ("Refresh (%{keys})", "Refresh"),
    ("Reset text size (%{keys})", "Reset text size"),
    ("Search (%{keys})", "Search"),
    ("Select folder (%{keys})", "Select folder"),
    (
        "Show all file-view shortcuts (%{keys})",
        "Show all file-view shortcuts",
    ),
    ("Show sidebar (%{keys})", "Show sidebar"),
    ("Toggle sidebar (%{keys})", "Toggle sidebar"),
    ("%{keys} Shortcuts", "Shortcuts"),
    ("%{keys}  navigate", ""),
    ("%{keys}  open containing folder", ""),
    ("%{keys}  run", ""),
    ("%{keys}  switch", ""),
    ("%{keys}  look inside", ""),
    ("%{keys}  go back", ""),
    ("%{keys}  close", ""),
    ("Press %{keys} to paste into a supported directory.", ""),
];

/// Runs `render` now and whenever the active map or its keys change, for text
/// that shows shortcuts on a widget built once.
pub(crate) fn follow_keys<W: IsA<gtk::Widget>>(widget: &W, render: impl Fn(&W) + 'static) {
    let preferences = super::preferences::PreferenceManager::shared();
    preferences.bind_preference(
        widget,
        super::preferences::PreferenceManager::shown_keys,
        move |widget, _| render(widget.downcast_ref::<W>().expect("widget that shows keys")),
    );
}

/// An icon-only button's tooltip that names its shortcut.
pub(crate) fn follow_tooltip(widget: &impl IsA<gtk::Widget>, message: &'static str, keys: Keys) {
    follow_keys(widget.upcast_ref::<gtk::Widget>(), move |widget| {
        widget.set_tooltip_text(Some(&with_keys(message, keys)));
    });
}

/// An accessible label that names a shortcut.
pub(crate) fn follow_label(widget: &impl IsA<gtk::Widget>, message: &'static str, keys: Keys) {
    follow_keys(widget.upcast_ref::<gtk::Widget>(), move |widget| {
        super::accessibility::set_label(widget, &with_keys(message, keys));
    });
}

/// An accessible description that names a shortcut.
pub(crate) fn follow_description(
    widget: &impl IsA<gtk::Widget>,
    message: &'static str,
    keys: Keys,
) {
    follow_keys(widget.upcast_ref::<gtk::Widget>(), move |widget| {
        super::accessibility::set_description(widget, Some(&with_keys(message, keys)));
    });
}

/// Pango markup for a legend: each shortcut in bold before its action.
pub(crate) fn legend_markup(hints: &[(Keys, &str)]) -> String {
    hints
        .iter()
        .map(|(keys, action)| {
            format!(
                "<b>{}</b> {}",
                gtk::glib::markup_escape_text(&keys::label(keys)),
                gtk::glib::markup_escape_text(&crate::i18n::tr(action))
            )
        })
        .collect::<Vec<_>>()
        .join("   ")
}

const IN_ANY_PREVIEW: &str = "%{keys} in any preview";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ContextHint {
    None,
    Preview,
    /// The file chooser previews with Space only; it has no 10xer `i` preview.
    ChooserPreview,
    CopyPath,
    CopyPaths,
    Rename,
    Cut,
    Copy,
    Duplicate,
    Paste,
    Pin,
    MoveTo,
    CopyTo,
    Restore,
    RemoveFromRecent,
    Terminal,
    Trash,
    PermanentDelete,
    Open,
    OpenInNewTab,
    OpenInNewWindow,
    Properties,
    ContainingFolder,
    NewFolder,
    SelectAll,
    SelectByPattern,
    Refresh,
    UndoHistory,
    Shelf,
    HiddenFiles,
}

/// Only the 10xer map honors `scope.chooser`: portal choosers show the footer
/// and dispatch F1 only in 10xer mode, so the default map has no chooser view.
/// Rows whose keys the user unbound are left out.
pub(crate) fn reference_sections(scope: ReferenceScope) -> Vec<ReferenceSection> {
    let mut sections = if super::tenxer_mode::chrome_suppressed() {
        tenxer_sections(scope.mode, scope.chooser)
    } else {
        default_sections(scope.mode)
    };
    for section in &mut sections {
        section.rows.retain(|row| row.keys.is_bound());
    }
    sections.retain(|section| !section.rows.is_empty());
    sections
}

pub(crate) fn context_hint_for(
    hint: ContextHint,
    preferences: &super::preferences::PreferenceManager,
) -> Option<Keys> {
    if preferences.tenxer_mode() {
        tenxer_hint(hint)
    } else {
        default_hint(hint, preferences.type_to_search_active())
    }
}

/// The binding a menu row's `accel` carries; only the first alternative fits.
pub(crate) fn menu_accelerator(keys: Keys) -> Option<Binding> {
    match keys {
        One(shown) => shown.primary(),
        Any(shown) => shown.first().and_then(|shown| shown.primary()),
        Chord(_) | Keys::Digits(_) | Keys::Letters(_) | Mixed(_) => None,
    }
}

fn default_sections(mode: BrowserMode) -> Vec<ReferenceSection> {
    vec![
        ReferenceSection {
            title: navigation_title(mode),
            rows: default_navigation(mode),
        },
        ReferenceSection {
            title: "Files and selection",
            rows: DEFAULT_FILES.to_vec(),
        },
        ReferenceSection {
            title: "Search and tools",
            rows: DEFAULT_TOOLS.to_vec(),
        },
        ReferenceSection {
            title: "Projects",
            rows: PROJECTS.to_vec(),
        },
        ReferenceSection {
            title: "Preview media",
            rows: MEDIA.to_vec(),
        },
        ReferenceSection {
            title: "Custom actions",
            rows: custom_action_rows(),
        },
    ]
}

/// One row per slot; only the slots a user binds show.
fn custom_action_rows() -> Vec<Shortcut> {
    keys::CUSTOM_ACTIONS
        .iter()
        .zip(1..)
        .map(|(slot, number)| Shortcut {
            number: Some(number),
            ..row(One(slot.shown()), CUSTOM_ACTION)
        })
        .collect()
}

/// A custom action slot's name, in the reference and in Settings.
pub(crate) const CUSTOM_ACTION: &str = "Custom action %{number}";

fn tenxer_sections(mode: BrowserMode, chooser: Option<ChooserScope>) -> Vec<ReferenceSection> {
    let mut sections = vec![ReferenceSection {
        title: navigation_title(mode),
        rows: tenxer_navigation(mode, chooser.is_some()),
    }];
    if let Some(chooser) = chooser {
        sections.push(ReferenceSection {
            title: "File chooser",
            rows: chooser_requests(chooser),
        });
    }
    sections.extend([
        ReferenceSection {
            title: "Places",
            rows: tenxer_places(chooser.is_some()),
        },
        ReferenceSection {
            title: "Files and selection",
            rows: chooser.map_or_else(|| TENXER_FILES.to_vec(), chooser_files),
        },
        ReferenceSection {
            title: "Preview",
            rows: tenxer_preview(mode, chooser.is_some()),
        },
        ReferenceSection {
            title: "Search and tools",
            rows: tenxer_tools(mode, chooser),
        },
        ReferenceSection {
            title: "Preview media",
            rows: MEDIA.to_vec(),
        },
    ]);
    if chooser.is_none() {
        sections.push(ReferenceSection {
            title: "Projects",
            rows: PROJECTS.to_vec(),
        });
    }
    let mode_rows = tenxer_mode_rows(mode, chooser.is_some(), &sections);
    let mode_index = sections
        .iter()
        .position(|section| section.title == "Search and tools")
        .expect("search section");
    sections.insert(
        mode_index,
        ReferenceSection {
            title: "10xer mode",
            rows: mode_rows,
        },
    );
    sections
}

fn navigation_title(mode: BrowserMode) -> &'static str {
    match mode {
        BrowserMode::Columns => "Columns navigation",
        BrowserMode::Icons => "Icons navigation",
        BrowserMode::List => "List navigation",
    }
}

fn default_hint(hint: ContextHint, type_to_search: bool) -> Option<Keys> {
    // Type-to-search takes the plain keys these ship with.
    let typed_only = |command: keys::Command| {
        command
            .bindings_in(keys::Map::Default)
            .iter()
            .all(|binding| binding.is_typed())
    };
    Some(One(match hint {
        ContextHint::None
        | ContextHint::MoveTo
        | ContextHint::CopyTo
        | ContextHint::Restore
        | ContextHint::RemoveFromRecent => return None,
        ContextHint::CopyPath | ContextHint::CopyPaths
            if type_to_search && typed_only(COPY_PATH) =>
        {
            return None;
        }
        ContextHint::Pin if type_to_search && typed_only(PIN) => return None,
        ContextHint::Preview | ContextHint::ChooserPreview => PREVIEW.shown(),
        ContextHint::CopyPath | ContextHint::CopyPaths => COPY_PATH.shown(),
        ContextHint::Pin => PIN.shown(),
        ContextHint::Rename => RENAME.shown(),
        ContextHint::Cut => CUT.shown(),
        ContextHint::Copy => COPY.shown(),
        ContextHint::Duplicate => DUPLICATE.shown(),
        ContextHint::Paste => PASTE.shown(),
        ContextHint::Terminal => TERMINAL.shown(),
        ContextHint::Trash => MOVE_TO_TRASH.shown(),
        ContextHint::PermanentDelete => DELETE_PERMANENTLY.shown(),
        ContextHint::Open => ENTER.shown(),
        ContextHint::OpenInNewTab => OPEN_IN_NEW_TAB.shown(),
        ContextHint::OpenInNewWindow => OPEN_IN_NEW_WINDOW.shown(),
        ContextHint::Properties => PROPERTIES.shown(),
        ContextHint::ContainingFolder => OPEN_CONTAINING_FOLDER.shown(),
        ContextHint::NewFolder => NEW_FOLDER.shown(),
        ContextHint::SelectAll => SELECT_ALL.shown(),
        ContextHint::SelectByPattern => SELECT_BY_PATTERN.shown(),
        ContextHint::Refresh => REFRESH.shown(),
        ContextHint::UndoHistory => UNDO_HISTORY.shown(),
        ContextHint::Shelf => SHELF_ADD.shown(),
        ContextHint::HiddenFiles => HIDDEN_FILES.alternate(0).shown(),
    }))
}

fn tenxer_hint(hint: ContextHint) -> Option<Keys> {
    Some(One(match hint {
        ContextHint::Preview => PREVIEW.shown(),
        ContextHint::Cut => YANK_CUT.shown(),
        ContextHint::Copy => YANK.shown(),
        ContextHint::Paste => PASTE_KEEP_BOTH.shown(),
        ContextHint::Trash => MOVE_TO_TRASH.alternate(0).shown(),
        ContextHint::PermanentDelete => DELETE_PERMANENTLY.alternate(0).shown(),
        ContextHint::MoveTo => MOVE_TO.shown(),
        ContextHint::CopyTo => COPY_TO.shown(),
        ContextHint::Restore => RESTORE.shown(),
        ContextHint::Rename => RENAME.alternate(0).shown(),
        ContextHint::None
        | ContextHint::ChooserPreview
        | ContextHint::CopyPath
        | ContextHint::CopyPaths
        | ContextHint::Duplicate
        | ContextHint::Pin
        | ContextHint::Terminal => return None,
        other => return default_hint(other, false),
    }))
}

pub(crate) fn command_sections(map: keys::Map) -> Vec<(&'static str, Vec<keys::Command>)> {
    let mut merged: Vec<(&'static str, Vec<keys::Command>)> = Vec::new();
    for sections in scoped_sections(map == keys::Map::Tenxer) {
        let mut previous = None;
        for section in sections {
            let index = merged_section(&mut merged, merged_title(section.title), previous);
            previous = Some(index);
            add_section_commands(&mut merged[index].1, &section);
        }
    }
    merged
}

fn merged_title(title: &'static str) -> &'static str {
    if NAVIGATION_TITLES.contains(&title) {
        NAVIGATION
    } else {
        title
    }
}

/// The index of `title`'s section, inserted after `previous` when new so
/// sections keep the order their scopes give them.
fn merged_section(
    merged: &mut Vec<(&'static str, Vec<keys::Command>)>,
    title: &'static str,
    previous: Option<usize>,
) -> usize {
    if let Some(index) = merged.iter().position(|(merged, _)| *merged == title) {
        return index;
    }
    let index = previous.map_or(0, |previous| previous + 1);
    merged.insert(index, (title, Vec::new()));
    index
}

fn add_section_commands(commands: &mut Vec<keys::Command>, section: &ReferenceSection) {
    for command in section.rows.iter().flat_map(shortcut_commands) {
        if !commands.contains(&command) {
            commands.push(command);
        }
    }
}

/// The commands a row shows: its own and those its action names.
fn shortcut_commands(shortcut: &Shortcut) -> Vec<keys::Command> {
    let mentioned = match shortcut.mention {
        Some(Mention::Keys(keys)) => keys.commands(),
        Some(Mention::Held(_)) | None => Vec::new(),
    };
    shortcut
        .keys
        .commands()
        .into_iter()
        .chain(mentioned)
        .collect()
}
/// The one title [`command_sections`] gives the navigation sections.
const NAVIGATION: &str = "Navigation";

const NAVIGATION_TITLES: [&str; 3] = ["Columns navigation", "Icons navigation", "List navigation"];

/// One map's sections in every scope it has.
fn scoped_sections(tenxer: bool) -> Vec<Vec<ReferenceSection>> {
    let mut scopes = Vec::new();
    for mode in [BrowserMode::Columns, BrowserMode::Icons, BrowserMode::List] {
        if tenxer {
            scopes.extend(tenxer_scopes(mode));
        } else {
            scopes.push(default_sections(mode));
        }
    }
    scopes
}

/// The window's sections and those of every chooser request.
fn tenxer_scopes(mode: BrowserMode) -> Vec<Vec<ReferenceSection>> {
    let mut scopes = vec![tenxer_sections(mode, None)];
    for request in [
        ChooserRequest::Files,
        ChooserRequest::Folders,
        ChooserRequest::SaveFile,
        ChooserRequest::SaveFiles,
    ] {
        for multiple in [false, true] {
            scopes.push(tenxer_sections(
                mode,
                Some(ChooserScope {
                    request,
                    multiple,
                    confined: false,
                }),
            ));
        }
    }
    scopes
}
