// SPDX-License-Identifier: MIT

use super::*;
use crate::{
    adapters::LocalFileSource,
    test_support::gtk_test,
    ui::browser::{BrowserView, peek::PeekBehavior},
};

fn wait_until(condition: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(std::time::Instant::now() < deadline, "timed out");
        while glib::MainContext::default().pending() {
            glib::MainContext::default().iteration(false);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Fixture {
    view: BrowserView,
    window: gtk::Window,
    directory: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().expect("folder");
        for path in ["work/plans/old", "work/drafts", "empty"] {
            std::fs::create_dir_all(directory.path().join(path)).expect("folder");
        }
        std::fs::write(directory.path().join("work/note.txt"), "note").expect("file");
        let view = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
        let window = gtk::Window::builder()
            .default_width(900)
            .default_height(650)
            .child(&view.widget())
            .build();
        window.present();
        view.navigate_location(Location::local(directory.path()));
        wait_until(|| {
            view.browser()
                .column_snapshot(0)
                .is_some_and(|column| !column.loading)
        });
        Self {
            view,
            window,
            directory,
        }
    }

    fn folder(&self, path: &str) -> Location {
        Location::local(self.directory.path().join(path))
    }

    fn hold(&self, level: usize, path: &str) {
        let row = self.view.state.overlay.clone().upcast::<gtk::Widget>();
        let row = HeldRow {
            row: row.downgrade(),
            x: 40.0,
        };
        self.view.state.hold_at(level, &self.folder(path), row);
    }

    fn shown(&self) -> Vec<Location> {
        self.view
            .state
            .drop_panels
            .open
            .borrow()
            .iter()
            .map(|panel| panel.folder.clone())
            .collect()
    }

    fn at(&self) -> Option<Location> {
        self.view.browser().active_location()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.view.state.close_drop_panels();
        self.view.browser().bump_navigation_generation();
        self.view.browser().clear_observer();
        self.window.destroy();
    }
}

#[test]
fn a_held_folder_opens_panels_level_by_level_until_the_pointer_leaves() {
    gtk_test(
        "ui::browser::drop_panels::tests::a_held_folder_opens_panels_level_by_level_until_the_pointer_leaves",
        || {
            let fixture = Fixture::new();
            fixture.hold(0, "work");
            wait_until(|| fixture.shown() == [fixture.folder("work")]);

            fixture.hold(1, "work/plans");
            let both = [fixture.folder("work"), fixture.folder("work/plans")];
            wait_until(|| fixture.shown() == both);

            // Crossing from one panel to another only passes through a gap.
            fixture.view.state.leave_drop_panels();
            fixture.hold(1, "work/plans");
            assert_eq!(fixture.shown(), both);

            fixture.view.state.leave_drop_panels();
            wait_until(|| fixture.shown().is_empty());
        },
    );
}

#[test]
fn a_folder_without_subfolders_opens_as_before_and_one_with_a_panel_waits_longer() {
    gtk_test(
        "ui::browser::drop_panels::tests::a_folder_without_subfolders_opens_as_before_and_one_with_a_panel_waits_longer",
        || {
            let fixture = Fixture::new();
            let start = fixture.at();
            fixture.hold(0, "work");
            wait_until(|| !fixture.shown().is_empty());
            fixture.view.state.open_held_folder(fixture.folder("work"));
            assert_eq!(fixture.at(), start);
            wait_until(|| fixture.at() == Some(fixture.folder("work")));
            assert!(fixture.shown().is_empty());

            fixture.hold(0, "empty");
            fixture.view.state.open_held_folder(fixture.folder("empty"));
            assert_eq!(fixture.at(), Some(fixture.folder("empty")));
        },
    );
}

#[test]
fn panels_stay_inside_the_window_and_open_left_when_the_right_is_full() {
    let place = |sides, top| {
        panel_position(PanelSpace {
            sides,
            top,
            height: 200.0,
            area: (900.0, 600.0),
        })
    };
    assert_eq!(place((76.0, 124.0), 50.0), (124, 50));
    assert_eq!(place((826.0, 874.0), 500.0), (826 - WIDTH, 400));
    assert_eq!(place((100.0, 800.0), 50.0), (900 - WIDTH, 50));
}
