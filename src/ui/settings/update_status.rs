// SPDX-License-Identifier: MIT

use super::*;
use crate::services::{InstallRequest, Listeners};

type Handler = Rc<dyn Fn(Option<&UpdateCheck>)>;

thread_local! {
    static CURRENT: RefCell<Option<Rc<UpdateCheck>>> = const { RefCell::new(None) };
    static HANDLERS: Rc<Listeners<Handler>> = Rc::new(Listeners::new());
}

pub(super) fn publish(result: UpdateCheck) {
    let check = Rc::new(result);
    CURRENT.replace(Some(check.clone()));
    HANDLERS.with(|handlers| handlers.notify(|handler| handler(Some(&check))));
}

pub(super) fn clear() {
    CURRENT.take();
    HANDLERS.with(|handlers| handlers.notify(|handler| handler(None)));
}

/// Rows keep their last rendering until the next result lands.
pub(super) fn forget() {
    CURRENT.take();
}

pub(super) fn available() -> CachedUpdate {
    let current = CURRENT.with_borrow(Clone::clone)?;
    match &*current {
        UpdateCheck::Available { release, install } => Some((release.clone(), install.clone())),
        UpdateCheck::UpToDate | UpdateCheck::Failed(_) => None,
    }
}

pub(super) struct View {
    pub title: gtk::Label,
    pub icon: gtk::Image,
    pub status: gtk::Label,
    pub button: gtk::Button,
    pub notes: ReleaseNotesCard,
    pub pending: Rc<RefCell<Option<InstallRequest>>>,
    pub checking: Rc<Cell<bool>>,
    pub install_underway: Rc<dyn Fn() -> bool>,
}

impl View {
    pub(super) fn bind(self, anchor: &gtk::Box) {
        let handler: Handler = Rc::new(move |check| self.apply(check));
        let guard = RefCell::new(Some(
            HANDLERS.with(|handlers| handlers.add(handler.clone())),
        ));
        anchor.connect_destroy(move |_| {
            guard.take();
        });
        let current = CURRENT.with_borrow(Clone::clone);
        handler(current.as_deref());
    }

    fn apply(&self, check: Option<&UpdateCheck>) {
        if (self.install_underway)() {
            return;
        }
        let Some(result) = check else {
            if self.checking.get() {
                return;
            }
            self.pending.take();
            self.title.set_text(&crate::i18n::tr("Check for updates"));
            self.status.set_text(&installed_version_status(
                &crate::build_info::installed_version(),
                crate::build_info::build_kind(),
            ));
            crate::assets::set_primary_icon(&self.icon, icons::INFO);
            self.button.set_label(&crate::i18n::tr("Check now"));
            self.button.set_sensitive(true);
            self.notes.container.set_visible(false);
            return;
        };
        crate::assets::set_primary_icon(
            &self.icon,
            match result {
                UpdateCheck::UpToDate => icons::CIRCLE_CHECK,
                UpdateCheck::Available { .. } => icons::DOWNLOADS,
                UpdateCheck::Failed(_) => icons::TRIANGLE_ALERT,
            },
        );
        self.title.set_text(&crate::i18n::tr(match result {
            UpdateCheck::UpToDate => "Strata is up to date",
            UpdateCheck::Available { .. } => "An update is available",
            UpdateCheck::Failed(_) => "Couldn't check for updates",
        }));
        crate::ui::accessibility::set_link_markup(&self.status, &update_check_message(result));
        self.pending.take();
        self.button.set_label(&crate::i18n::tr("Check now"));
        self.notes
            .container
            .set_visible(shows_available_release_notes(result));
        if let UpdateCheck::Available { release, install } = result {
            show_release_notes(&self.notes, release);
            self.pending.replace(Some(install.clone()));
            self.button
                .set_label(&super::install::offer_label("Install update"));
        }
        self.button.set_sensitive(true);
        self.checking.set(false);
    }
}
