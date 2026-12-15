// SPDX-License-Identifier: MIT

//! The style of each customized item, the styles and name rules the user saved, and this
//! session's style edits, which can be undone as whole batches.

use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

use super::*;
use crate::{
    assets::folder_symbols::is_folder_symbol,
    model::{FolderLook, FolderSymbol, SymbolKind, folder_rule_matches},
};

const UNDO_LIMIT: usize = 100;
/// A slider drag reports many values; the ones this close together undo as one.
const SLIDE_PAUSE: Duration = Duration::from_millis(1500);

/// A look and a symbol as saved, so values from a newer SFE survive being copied around.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ItemStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl ItemStyle {
    pub fn new(look: &FolderLook, symbol: Option<&FolderSymbol>) -> Self {
        Self {
            color: look.to_preference_string(),
            icon: symbol.map(FolderSymbol::to_preference_string),
        }
    }

    pub fn look(&self) -> FolderLook {
        self.color
            .as_deref()
            .and_then(FolderLook::parse)
            .unwrap_or_default()
    }

    pub fn symbol(&self) -> Option<FolderSymbol> {
        usable_symbol(self.icon.as_deref()?)
    }

    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.icon.is_none()
    }

    fn picture(&self) -> Option<String> {
        match self.symbol()?.kind {
            SymbolKind::Picture(id) => Some(id),
            _ => None,
        }
    }
}

/// The saved symbol, unless it names an icon SFE does not offer.
fn usable_symbol(value: &str) -> Option<FolderSymbol> {
    FolderSymbol::parse(value).filter(|symbol| match &symbol.kind {
        SymbolKind::Icon(name) => is_folder_symbol(name),
        _ => true,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StyleEdit {
    /// One undo step of its own.
    Step,
    /// Part of a continuous change, such as a slider drag or typing.
    Slide,
}

struct UndoStep {
    before: Vec<(PathBuf, ItemStyle)>,
    edit: StyleEdit,
    at: Instant,
}

impl UndoStep {
    fn covers(&self, paths: &[PathBuf]) -> bool {
        self.before.len() == paths.len()
            && self
                .before
                .iter()
                .zip(paths)
                .all(|((path, _), other)| path == other)
    }
}

#[derive(Default)]
pub(super) struct StyleHistory {
    steps: RefCell<VecDeque<UndoStep>>,
}

impl StyleHistory {
    fn record(&self, before: Vec<(PathBuf, ItemStyle)>, edit: StyleEdit) {
        let mut steps = self.steps.borrow_mut();
        let paths: Vec<_> = before.iter().map(|(path, _)| path.clone()).collect();
        if edit == StyleEdit::Slide
            && let Some(last) = steps.back_mut()
            && last.edit == StyleEdit::Slide
            && last.at.elapsed() < SLIDE_PAUSE
            && last.covers(&paths)
        {
            last.at = Instant::now();
            return;
        }
        steps.push_back(UndoStep {
            before,
            edit,
            at: Instant::now(),
        });
        if steps.len() > UNDO_LIMIT {
            steps.pop_front();
        }
    }

    fn can_undo(&self, paths: &[PathBuf]) -> bool {
        self.steps.borrow().iter().any(|step| step.covers(paths))
    }

    fn take(&self, paths: &[PathBuf]) -> Option<UndoStep> {
        let mut steps = self.steps.borrow_mut();
        let index = steps.iter().rposition(|step| step.covers(paths))?;
        steps.remove(index)
    }
}

fn set_entry(map: &mut HashMap<String, String>, key: &str, value: Option<String>) {
    match value {
        Some(value) => {
            map.insert(key.to_owned(), value);
        }
        None => {
            map.remove(key);
        }
    }
}

impl Preferences {
    fn own_style(&self, key: &str) -> ItemStyle {
        ItemStyle {
            color: self.folder_colors.get(key).cloned(),
            icon: self.custom_icons.get(key).cloned(),
        }
    }

    fn rule_style(&self, path: &Path) -> Option<&ItemStyle> {
        if self.folder_rules.is_empty() {
            return None;
        }
        let name = path.file_name()?.to_string_lossy();
        self.folder_rules
            .iter()
            .filter(|(pattern, _)| folder_rule_matches(pattern, &name))
            // A full name is a closer match than a pattern.
            .min_by_key(|(pattern, _)| pattern.contains('*'))
            .map(|(_, style)| style)
    }

    /// The style of the nearest folder above that shares its own.
    fn inherited_style(&self, path: &Path) -> Option<ItemStyle> {
        if self.folder_colors.is_empty() {
            return None;
        }
        path.ancestors().skip(1).find_map(|folder| {
            let key = folder.to_string_lossy();
            FolderLook::covers_subfolders(self.folder_colors.get(key.as_ref())?)
                .then(|| self.own_style(&key))
        })
    }
}

impl PreferenceManager {
    /// What the user set for exactly this item.
    pub fn item_style(&self, path: &Path) -> ItemStyle {
        self.preferences.borrow().own_style(&path.to_string_lossy())
    }

    /// What a folder is drawn with: its own style, else a matching name rule, else the
    /// style a folder above it shares.
    pub fn folder_style(&self, path: &Path) -> ItemStyle {
        let preferences = self.preferences.borrow();
        let own = preferences.own_style(&path.to_string_lossy());
        if !own.is_empty() {
            return own;
        }
        preferences
            .rule_style(path)
            .cloned()
            .or_else(|| preferences.inherited_style(path))
            .unwrap_or_default()
    }

    /// Gives each item its style and remembers the old ones as a single undo step.
    pub fn set_item_styles(
        self: &Rc<Self>,
        styles: impl IntoIterator<Item = (PathBuf, ItemStyle)>,
        edit: StyleEdit,
    ) {
        let styles: Vec<_> = styles.into_iter().collect();
        let before: Vec<_> = styles
            .iter()
            .map(|(path, _)| (path.clone(), self.item_style(path)))
            .collect();
        if before == styles {
            return;
        }
        self.style_history.record(before, edit);
        self.write_item_styles(styles);
    }

    pub fn can_undo_item_styles(&self, paths: &[PathBuf]) -> bool {
        self.style_history.can_undo(paths)
    }

    /// Takes back the last edit made to exactly these items together.
    pub fn undo_item_styles(self: &Rc<Self>, paths: &[PathBuf]) {
        if let Some(step) = self.style_history.take(paths) {
            self.write_item_styles(step.before);
        }
    }

    fn write_item_styles(self: &Rc<Self>, styles: Vec<(PathBuf, ItemStyle)>) {
        let mut paths = Vec::with_capacity(styles.len());
        {
            let mut preferences = self.preferences.borrow_mut();
            for (path, style) in styles {
                let key = path.to_string_lossy();
                set_entry(&mut preferences.folder_colors, &key, style.color);
                set_entry(&mut preferences.custom_icons, &key, style.icon);
                paths.push(path);
            }
        }
        self.finish_item_customization_change(&paths);
    }

    pub fn saved_folder_styles(&self) -> BTreeMap<String, ItemStyle> {
        self.preferences.borrow().folder_styles.clone()
    }

    /// Adds, replaces or, with `None`, removes a saved style.
    pub fn set_saved_folder_style(&self, name: &str, style: Option<ItemStyle>) {
        set_named(
            &mut self.preferences.borrow_mut().folder_styles,
            name,
            style,
        );
        self.save_preferences();
    }

    /// Styles by folder-name pattern.
    pub fn folder_rules(&self) -> BTreeMap<String, ItemStyle> {
        self.preferences.borrow().folder_rules.clone()
    }

    pub fn set_folder_rule(&self, pattern: &str, style: Option<ItemStyle>) {
        set_named(
            &mut self.preferences.borrow_mut().folder_rules,
            pattern,
            style,
        );
        self.save_preferences();
        super::super::thumbnail::refresh_all_customized_icons();
    }

    /// Every picture a style still needs, including ones Undo or Put back would bring back.
    pub fn pictures_in_use(&self) -> std::collections::HashSet<String> {
        let preferences = self.preferences.borrow();
        let steps = self.style_history.steps.borrow();
        let icon_only = |icon: &String| ItemStyle {
            color: None,
            icon: Some(icon.clone()),
        };
        preferences
            .custom_icons
            .values()
            .map(icon_only)
            .chain(self.trashed_icons().iter().map(icon_only))
            .chain(preferences.folder_styles.values().cloned())
            .chain(preferences.folder_rules.values().cloned())
            .chain(
                steps
                    .iter()
                    .flat_map(|step| step.before.iter().map(|(_, style)| style.clone())),
            )
            .filter_map(|style| style.picture())
            .collect()
    }
}

fn set_named(map: &mut BTreeMap<String, ItemStyle>, name: &str, style: Option<ItemStyle>) {
    let name = name.trim();
    match style {
        Some(style) if !name.is_empty() && !style.is_empty() => {
            map.insert(name.to_owned(), style);
        }
        Some(_) => {}
        None => {
            map.remove(name);
        }
    }
}

/// Direct access for tests that only care about a color or an icon.
#[cfg(test)]
impl PreferenceManager {
    pub fn folder_color(&self, path: &Path) -> Option<crate::model::FolderColorValue> {
        self.item_style(path).look().color
    }

    pub fn set_folder_color(&self, path: &Path, color: Option<crate::model::FolderColorValue>) {
        let style = self.item_style(path);
        let look = FolderLook {
            color,
            ..style.look()
        };
        self.save_item_style(
            path,
            ItemStyle {
                color: look.to_preference_string(),
                ..style
            },
        );
    }

    pub fn set_custom_icon(&self, path: &Path, icon: Option<&str>) {
        let style = ItemStyle {
            icon: icon.map(str::to_owned),
            ..self.item_style(path)
        };
        self.save_item_style(path, style);
    }

    pub fn clear_item_customization(&self, path: &Path) {
        self.save_item_style(path, ItemStyle::default());
    }

    fn save_item_style(&self, path: &Path, style: ItemStyle) {
        {
            let key = path.to_string_lossy();
            let mut preferences = self.preferences.borrow_mut();
            set_entry(&mut preferences.folder_colors, &key, style.color);
            set_entry(&mut preferences.custom_icons, &key, style.icon);
        }
        self.save_preferences();
        super::super::thumbnail::refresh_customized_icons_within(&[path.to_path_buf()]);
    }
}
