// SPDX-License-Identifier: MIT

use crate::model::{FolderLook, FolderSymbol};
use crate::ui::preferences::{ItemStyle, PreferenceManager, StyleEdit};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

const PREVIEW_PX: i32 = 88;

/// The items a Customize dialog works on.
pub(in crate::ui) struct Targets {
    pub(in crate::ui) paths: Vec<PathBuf>,
    /// Only folders have shapes, materials and placed symbols.
    pub(in crate::ui) folders: bool,
    pub(in crate::ui) fallback_icon: &'static str,
}

type Observer = Rc<dyn Fn(&FolderLook, Option<&FolderSymbol>)>;

/// Applies every edit to all targets at once. Controls show the first target's style and
/// hold the editor weakly; the dialog's layer owns it.
pub(super) struct Editor {
    pub(super) targets: Targets,
    pub(super) preview: gtk::Image,
    observers: RefCell<Vec<Observer>>,
    showing: Cell<bool>,
}

impl Editor {
    pub(super) fn new(targets: Targets) -> Rc<Self> {
        Rc::new(Self {
            targets,
            preview: gtk::Image::new(),
            observers: RefCell::default(),
            showing: Cell::new(false),
        })
    }

    /// The first target's style, which the controls show.
    pub(super) fn style(&self) -> ItemStyle {
        self.targets
            .paths
            .first()
            .map(|path| PreferenceManager::shared().item_style(path))
            .unwrap_or_default()
    }

    pub(super) fn any_styled(&self) -> bool {
        let preferences = PreferenceManager::shared();
        self.targets
            .paths
            .iter()
            .any(|path| !preferences.item_style(path).is_empty())
    }

    /// Calls `show` with the shown style on every [`Self::refresh`], which each edit ends in.
    pub(super) fn observe(&self, show: impl Fn(&FolderLook, Option<&FolderSymbol>) + 'static) {
        self.observers.borrow_mut().push(Rc::new(show));
    }

    pub(super) fn refresh(&self) {
        if let Some(path) = self.targets.paths.first() {
            crate::ui::thumbnail::show_customized_icon_image(
                &self.preview,
                path,
                self.targets.fallback_icon,
                PREVIEW_PX,
            );
        }
        let style = self.style();
        let (look, symbol) = (style.look(), style.symbol());
        let observers = self.observers.borrow().clone();
        self.showing.set(true);
        for observer in observers {
            observer(&look, symbol.as_ref());
        }
        self.showing.set(false);
    }

    /// Changes each target's own style, so what differs between them stays different.
    pub(super) fn edit(
        &self,
        edit: StyleEdit,
        change: impl Fn(&mut FolderLook, &mut Option<FolderSymbol>),
    ) {
        self.edit_each(edit, |_, look, symbol| change(look, symbol));
    }

    /// Like [`Self::edit`], with each target's position in the selection.
    pub(super) fn edit_each(
        &self,
        edit: StyleEdit,
        change: impl Fn(usize, &mut FolderLook, &mut Option<FolderSymbol>),
    ) {
        // Showing a style sets controls, whose signals must not count as edits.
        if self.showing.get() {
            return;
        }
        let preferences = PreferenceManager::shared();
        let styles: Vec<_> = self
            .targets
            .paths
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let style = preferences.item_style(path);
                (
                    path.clone(),
                    restyled(&style, |look, symbol| change(index, look, symbol)),
                )
            })
            .collect();
        preferences.set_item_styles(styles, edit);
        self.refresh();
    }

    pub(super) fn clear(&self) {
        self.edit(StyleEdit::Step, |look, symbol| {
            *look = FolderLook::default();
            *symbol = None;
        });
    }

    pub(super) fn can_undo(&self) -> bool {
        PreferenceManager::shared().can_undo_item_styles(&self.targets.paths)
    }

    pub(super) fn undo(&self) {
        PreferenceManager::shared().undo_item_styles(&self.targets.paths);
        self.refresh();
    }
}

pub(super) fn restyled(
    style: &ItemStyle,
    change: impl Fn(&mut FolderLook, &mut Option<FolderSymbol>),
) -> ItemStyle {
    let (mut look, mut symbol) = (style.look(), style.symbol());
    change(&mut look, &mut symbol);
    ItemStyle::new(&look, symbol.as_ref())
}
