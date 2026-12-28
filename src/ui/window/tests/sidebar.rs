// SPDX-License-Identifier: MIT

use std::time::{Duration, Instant};

use gtk::prelude::*;

use super::super::{
    browser_for_window, build_sidebar, move_pinned_place, pin_gap_index, pin_locations_at,
    sidebar_reorder_matches, sidebar_rows::sidebar_button,
};
use crate::model::Location;
use crate::test_support::gtk_test_with_env;
use crate::ui::preferences::PreferenceManager;

fn wait_until(condition: impl Fn() -> bool, waiting_for: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {waiting_for}"
        );
        gtk::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn saved_pins() -> Vec<(Location, String)> {
    crate::storage::writer::settle();
    let contents =
        std::fs::read(crate::adapters::bookmarks::pinned_places_path()).unwrap_or_default();
    crate::adapters::bookmarks::parse_pinned_places(&contents)
}

fn save_pins(places: &[(Location, String)]) {
    let path = crate::adapters::bookmarks::pinned_places_path();
    std::fs::create_dir_all(path.parent().expect("config folder")).expect("config folder");
    std::fs::write(
        &path,
        crate::adapters::bookmarks::serialize_pinned_places(places),
    )
    .expect("saved pins");
}

fn shows_label(widget: &gtk::Widget, text: &str) -> bool {
    if !widget.is_visible() {
        return false;
    }
    if widget
        .downcast_ref::<gtk::Label>()
        .is_some_and(|label| label.label() == text)
    {
        return true;
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if shows_label(&current, text) {
            return true;
        }
        child = current.next_sibling();
    }
    false
}

fn shows_class(widget: &gtk::Widget, class: &str) -> bool {
    widget.is_visible()
        && (widget.has_css_class(class)
            || std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
                .any(|child| shows_class(&child, class)))
}

#[test]
fn a_rejected_place_click_returns_the_highlight_to_the_open_location() {
    // Without a GVfs backend, network:// is rejected rather than opened.
    gtk_test_with_env(
        "ui::window::tests::sidebar::a_rejected_place_click_returns_the_highlight_to_the_open_location",
        [("GIO_USE_VFS", "local")],
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.set_sidebar_show_home(true);
            preferences.set_sidebar_show_network(true);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), preferences, false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let window = gtk::Window::builder()
                .child(&content)
                .default_width(1000)
                .default_height(600)
                .build();
            window.present();
            let row = |location: &Location| {
                sidebar
                    .state
                    .place_rows
                    .borrow()
                    .iter()
                    .find(|(candidate, _)| candidate == location)
                    .map(|(_, row)| row.clone())
                    .expect("sidebar place row")
            };
            let home = Location::local(gtk::glib::home_dir());
            let network = Location::uri("network:///");

            row(&home).emit_clicked();
            wait_until(
                || view.browser().active_location() == Some(home.clone()),
                "Home to open",
            );
            row(&network).emit_clicked();
            wait_until(
                || shows_label(&view.widget(), "Unable to open location"),
                "the Network rejection",
            );

            assert_eq!(view.browser().active_location(), Some(home.clone()));
            assert!(
                row(&home).has_css_class("active"),
                "Home stays open, so its row must keep the highlight"
            );
            assert!(
                !row(&network).has_css_class("active"),
                "the rejected Network row must not stay highlighted"
            );
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

#[test]
fn navigation_and_history_keep_only_the_current_sidebar_place_active() {
    gtk_test_with_env(
        "ui::window::tests::sidebar::navigation_and_history_keep_only_the_current_sidebar_place_active",
        [("GIO_USE_VFS", "local")],
        || {
            let directory = tempfile::tempdir().expect("places fixture");
            let a = Location::local(directory.path().join("a"));
            let b = Location::local(directory.path().join("b"));
            let child = Location::local(directory.path().join("a/child"));
            std::fs::create_dir_all(child.native_path().expect("native child folder"))
                .expect("child folder");
            std::fs::create_dir(b.native_path().expect("native second folder"))
                .expect("second folder");
            save_pins(&[(a.clone(), "A".into()), (b.clone(), "B".into())]);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let window = gtk::Window::builder().child(&content).build();
            window.present();
            let click = |location: &Location| {
                let row = sidebar
                    .state
                    .place_rows
                    .borrow()
                    .iter()
                    .find(|(candidate, _)| candidate == location)
                    .expect("place row")
                    .1
                    .clone();
                row.emit_clicked();
            };
            let expect = |location: &Location| {
                wait_until(
                    || view.browser().active_location().as_ref() == Some(location),
                    "navigation to commit",
                );
                for (candidate, row) in sidebar.state.place_rows.borrow().iter() {
                    assert_eq!(
                        row.has_css_class("active"),
                        candidate == location,
                        "current={location:?}, row={candidate:?}"
                    );
                }
            };
            click(&a);
            expect(&a);
            view.browser().navigate_location(child.clone(), true);
            expect(&child);
            view.browser().parent();
            expect(&a);
            click(&b);
            expect(&b);
            view.browser().back();
            expect(&a);
            view.browser().navigate_location(b.clone(), true);
            expect(&b);
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

#[test]
fn tags_section_lists_colours_in_use_and_opens_their_listing() {
    gtk_test_with_env(
        "ui::window::tests::sidebar::tags_section_lists_colours_in_use_and_opens_their_listing",
        [("GIO_USE_VFS", "local")],
        || {
            let directory = tempfile::tempdir().expect("tags fixture");
            let report = directory.path().join("report.txt");
            std::fs::write(&report, b"x").expect("file");
            if crate::services::file_tags::write(&report, &["work".into()]).is_err() {
                return;
            }
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let window = gtk::Window::builder().child(&content).build();
            window.present();
            sidebar.state.rebuild();
            let tag_rows = || {
                descendants(sidebar.state.widget.upcast_ref())
                    .into_iter()
                    .filter(|widget| widget.has_css_class("sidebar-tag-row"))
                    .count()
            };
            assert_eq!(tag_rows(), 0, "no colour in use, no Tags section");

            crate::ui::tag_colours::set_colour(
                vec![report],
                crate::ui::tag_colours::TagColour::Green,
                true,
                |_| {},
            );
            let green = Location::tag_view("green").expect("green listing");
            let row = || {
                sidebar
                    .state
                    .place_rows
                    .borrow()
                    .iter()
                    .find(|(candidate, _)| *candidate == green)
                    .map(|(_, row)| row.clone())
            };
            wait_until(|| row().is_some(), "the Tags section to appear");
            assert_eq!(tag_rows(), 1, "only the colour in use is listed");
            row().expect("green row").emit_clicked();
            wait_until(
                || view.browser().active_location().as_ref() == Some(&green),
                "the green listing to open",
            );
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

/// Saves a count of the home drive that found one folder, and gives that folder back.
fn save_a_count_with_videos() -> std::path::PathBuf {
    use crate::services::drive_summary::{
        Count, FileKind, FolderUse, KindUse, change, day_of, drive_key,
    };
    let home = gtk::glib::home_dir();
    let videos = home.join("Videos");
    std::fs::create_dir_all(&videos).expect("Videos folder");
    let drives = super::super::system_drives::system_drives(&home);
    let root = drives.last().expect("home drive").root.clone();
    let key = std::thread::spawn(move || drive_key(&root))
        .join()
        .expect("drive key");
    let now = gtk::glib::DateTime::now_local().expect("the time");
    let count = Count {
        at: now.to_unix(),
        day: day_of(&now),
        files: 3,
        bytes: 5_000_000,
        folders: vec![FolderUse {
            uri: gio::File::for_path(&videos).uri().to_string(),
            bytes: 4_000_000,
        }],
        kinds: vec![KindUse {
            kind: FileKind::Pictures,
            files: 3,
            bytes: 4_000_000,
        }],
        ..Count::default()
    };
    gtk::glib::MainContext::default()
        .block_on(change(move |saved| {
            saved.drives.entry(key).or_default().add_count(count);
        }))
        .expect("saved count");
    videos
}

#[test]
fn the_overview_shows_what_fills_a_drive_until_a_folder_is_opened() {
    gtk_test_with_env(
        "ui::window::tests::sidebar::the_overview_shows_what_fills_a_drive_until_a_folder_is_opened",
        [("GIO_USE_VFS", "local")],
        || {
            let videos = save_a_count_with_videos();
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let window = gtk::Window::builder().child(&content).build();
            window.present();
            sidebar.state.rebuild();
            let overview = Location::overview();
            assert!(
                sidebar
                    .state
                    .place_rows
                    .borrow()
                    .iter()
                    .any(|(place, _)| *place == overview),
                "the sidebar lists the Overview"
            );

            view.navigate_location(overview.clone());
            let page = || {
                descendants(&view.widget())
                    .into_iter()
                    .find(|widget| widget.has_css_class("overview-page"))
            };
            wait_until(
                || page().is_some_and(|page| page.is_drawable()),
                "the Overview page",
            );
            let page = page().expect("overview page");
            for name in ["This computer", "Projects"] {
                assert!(find_label(&page, name), "the Overview shows {name}");
            }
            wait_until(|| find_label(&page, "Videos"), "the counted folder");
            let row = find::<gtk::Button>(&page, |button| {
                button.has_css_class("overview-fill-row")
                    && find_label(button.upcast_ref(), "Videos")
            });
            assert!(row.is_focusable(), "rows take the keyboard");

            let types = find::<gtk::ToggleButton>(&page, |button| {
                button.label().as_deref() == Some("Types")
            });
            types.set_active(true);
            assert!(find_label(&page, "Pictures") && !find_label(&page, "Videos"));
            let folders = find::<gtk::ToggleButton>(&page, |button| {
                button.label().as_deref() == Some("Folders")
            });
            folders.set_active(true);

            view.set_view_mode(crate::ui::browser_modes::BrowserMode::Icons);
            assert!(page.is_drawable(), "a view switch keeps the Overview");

            let row = find::<gtk::Button>(&page, |button| {
                button.has_css_class("overview-fill-row")
                    && find_label(button.upcast_ref(), "Videos")
            });
            row.emit_clicked();
            let videos = Location::local(&videos);
            wait_until(
                || view.browser().active_location().as_ref() == Some(&videos),
                "the counted folder to open",
            );
            wait_until(
                || page.parent().is_none(),
                "the Overview to give way to the listing",
            );
            view.navigate_location(overview);
            wait_until(
                || {
                    descendants(&view.widget())
                        .iter()
                        .any(|widget| widget.has_css_class("overview-page") && widget.is_drawable())
                },
                "the Overview again",
            );
            assert_eq!(
                view.view_mode(),
                crate::ui::browser_modes::BrowserMode::Icons,
                "the Overview keeps the chosen view"
            );
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut widgets = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(current) = child {
        widgets.extend(descendants(&current));
        child = current.next_sibling();
    }
    widgets
}

#[track_caller]
fn find<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, matches: impl Fn(&T) -> bool) -> T {
    descendants(root.as_ref())
        .into_iter()
        .filter_map(|widget| widget.downcast::<T>().ok())
        .find(|widget| matches(widget))
        .expect("widget")
}

/// Unlike [`shows_label`], also matches inside a closed popover.
fn find_label(root: &gtk::Widget, text: &str) -> bool {
    descendants(root)
        .iter()
        .filter_map(|widget| widget.downcast_ref::<gtk::Label>())
        .any(|label| label.label() == text)
}

fn modal_layers(overlay: &gtk::Overlay) -> usize {
    descendants(overlay.upcast_ref())
        .iter()
        .filter(|widget| {
            widget.has_css_class("app-modal-layer") && !widget.has_css_class("dismissing")
        })
        .count()
}

#[test]
fn network_row_shows_a_connect_button_that_opens_the_form() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::network_row_shows_a_connect_button_that_opens_the_form",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.set_sidebar_show_network(true);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), preferences, false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&content));
            let window = gtk::Window::builder().child(&overlay).build();
            window.present();
            let network = Location::uri("network:///");
            let network_row = sidebar
                .state
                .place_rows
                .borrow()
                .iter()
                .find(|(candidate, _)| *candidate == network)
                .map(|(_, row)| row.clone())
                .expect("Network row");
            let shell = network_row.parent().expect("Network row shell");
            let connect = find::<gtk::Button>(&shell, |button| {
                button.has_css_class("sidebar-place-action")
            });
            assert!(
                connect.is_visible(),
                "the button shows without a right-click"
            );
            assert_eq!(
                connect.tooltip_text().as_deref(),
                Some("Connect to server…")
            );
            let mut outer = network_row.clone().upcast::<gtk::Widget>();
            while outer.parent().as_ref() != Some(sidebar.state.widget.upcast_ref()) {
                outer = outer.parent().expect("Network row inside the sidebar");
            }
            for neighbour in [outer.prev_sibling(), outer.next_sibling()] {
                assert!(
                    neighbour
                        .as_ref()
                        .is_some_and(super::super::sidebar_drop_feedback::is_gap),
                    "reorder gaps sit beside the whole Network row"
                );
            }
            connect.emit_clicked();
            assert_eq!(modal_layers(&overlay), 1, "the Connect form opens");
            window.destroy();
        },
    );
}

#[test]
fn local_drives_show_how_full_they_are_and_network_mounts_do_not() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::local_drives_show_how_full_they_are_and_network_mounts_do_not",
        || {
            let drive = tempfile::tempdir().expect("drive");
            let local = sidebar_button(crate::assets::icons::HARD_DRIVE, "Disk");
            super::super::sidebar_rows::attach_usage_bar(&local, drive.path().to_path_buf());
            let bar = find::<gtk::LevelBar>(&local, |bar| bar.has_css_class("sidebar-usage"));
            wait_until(|| bar.is_visible(), "the drive's usage to be read");
            assert!((0.0..=1.0).contains(&bar.value()));
            let free =
                find::<gtk::Label>(&local, |label| label.has_css_class("sidebar-usage-text"));
            assert!(
                free.is_visible() && free.label().contains(" free of "),
                "the free space is written under the bar, got {:?}",
                free.label()
            );
            assert!(find_label(local.upcast_ref(), "Disk"), "the name stays");
            let name = super::super::sidebar_rows::row_name_label(&local).expect("name label");
            assert_eq!(
                name.label(),
                "Disk",
                "renaming finds the name above the bar"
            );
            super::super::sidebar_rail::sync_sidebar_button(&local, true);
            assert!(
                !bar.is_drawable() && !name.is_visible(),
                "the rail shows only the icon"
            );
            assert_eq!(local.tooltip_text().as_deref(), Some("Disk"));
            super::super::sidebar_rail::sync_sidebar_button(&local, false);
            assert!(name.is_visible() && local.tooltip_text().is_none());

            let share = gtk::glib::user_runtime_dir().join("gvfs/smb-share:server=nas,share=media");
            let remote = sidebar_button(crate::assets::icons::HARD_DRIVE, "Share");
            super::super::sidebar_rows::attach_usage_bar(&remote, share);
            assert!(
                descendants(remote.upcast_ref())
                    .iter()
                    .all(|widget| !widget.is::<gtk::LevelBar>()),
                "network mounts are never asked"
            );
        },
    );
}

#[test]
fn the_places_fill_the_sidebar_height_while_particles_are_off() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::the_places_fill_the_sidebar_height_while_particles_are_off",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.set_effect_particles(false);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), preferences, false);
            let window = gtk::Window::builder()
                .child(&sidebar.widget)
                .default_height(600)
                .build();
            window.present();
            let layers = sidebar.widget.first_child().expect("sidebar layers");
            assert!(layers.compute_expand(gtk::Orientation::Vertical));
            wait_until(|| layers.height() > 0, "the sidebar to be laid out");
            assert!(
                layers.height() * 2 > sidebar.widget.height(),
                "places get the sidebar's height, not one row: {} of {}",
                layers.height(),
                sidebar.widget.height()
            );
            sidebar.disconnect();
            window.destroy();
        },
    );
}

#[test]
fn free_up_space_shows_in_the_trash_menu_only_when_turned_on() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::free_up_space_shows_in_the_trash_menu_only_when_turned_on",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.set_sidebar_show_trash(true);
            preferences.set_free_up_space(false);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), preferences.clone(), false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&content));
            let window = gtk::Window::builder().child(&overlay).build();
            window.present();
            let trash = place_row(&sidebar.state, "trash:///");
            let popover = find::<gtk::Popover>(&trash, |popover| {
                popover.has_css_class("folder-context-popover")
            });
            let entry = find::<gtk::Button>(&popover, |button| {
                find_label(button.upcast_ref(), "Free up space…")
            });
            popover.popup();
            assert!(!entry.is_visible(), "off by default");
            popover.popdown();

            preferences.set_free_up_space(true);
            popover.popup();
            assert!(entry.is_visible());
            entry.emit_clicked();
            assert_eq!(modal_layers(&overlay), 1, "the Free up space dialog opens");
            assert!(find_label(overlay.upcast_ref(), "Free up space"));
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

#[test]
fn closing_a_row_menu_returns_focus_to_where_it_was() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::closing_a_row_menu_returns_focus_to_where_it_was",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.set_sidebar_show_trash(true);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), preferences, false);
            let files = gtk::Button::with_label("files");
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&files);
            let window = gtk::Window::builder().child(&content).build();
            window.present();
            wait_until(|| files.is_mapped(), "the window");
            let trash = place_row(&sidebar.state, "trash:///");
            let popover = find::<gtk::Popover>(&trash, |popover| {
                popover.has_css_class("folder-context-popover")
            });
            let focused = || gtk::prelude::RootExt::focus(&window);

            for before in [files.upcast_ref::<gtk::Widget>(), trash.upcast_ref()] {
                gtk::prelude::RootExt::set_focus(&window, Some(before));
                press_secondary(&trash);
                wait_until(
                    || focused().is_some_and(|widget| widget.is_ancestor(&popover)),
                    "the menu to take focus",
                );
                popover.popdown();
                wait_until(|| !popover.is_mapped(), "the menu to close");
                // GTK may still move focus during the next frames.
                let settled = Instant::now() + Duration::from_millis(200);
                while Instant::now() < settled {
                    gtk::glib::MainContext::default().iteration(false);
                    std::thread::sleep(Duration::from_millis(2));
                }
                assert_eq!(focused().as_ref(), Some(before));
            }
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

fn place_row(state: &super::super::SidebarState, uri: &str) -> gtk::Button {
    state
        .place_rows
        .borrow()
        .iter()
        .find(|(location, _)| *location == Location::uri(uri))
        .map(|(_, row)| row.clone())
        .expect("sidebar row")
}

fn press_secondary(row: &gtk::Button) {
    let controllers = row.observe_controllers();
    let click = (0..controllers.n_items())
        .filter_map(|index| controllers.item(index))
        .filter_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
        .find(|click| click.button() == 3)
        .expect("a secondary click");
    click.emit_by_name::<()>("pressed", &[&1i32, &8.0f64, &8.0f64]);
}

#[test]
fn connect_to_server_stays_open_until_connecting_ends_and_pins_only_on_success() {
    // Without a GVfs backend an SMB share fails quickly and never reaches the network.
    gtk_test_with_env(
        "ui::window::tests::sidebar::connect_to_server_stays_open_until_connecting_ends_and_pins_only_on_success",
        [("GIO_USE_VFS", "local")],
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let preferences = PreferenceManager::shared();
            preferences.set_sidebar_show_network(true);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), preferences, false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&content));
            let window = gtk::Window::builder()
                .child(&overlay)
                .default_width(1000)
                .default_height(600)
                .build();
            window.present();
            let network = Location::uri("network:///");
            let network_row = sidebar
                .state
                .place_rows
                .borrow()
                .iter()
                .find(|(candidate, _)| *candidate == network)
                .map(|(_, row)| row.clone())
                .expect("Network row");
            let pins_before = saved_pins();

            find::<gtk::Button>(&network_row, |button| {
                button
                    .child()
                    .is_some_and(|child| find_label(&child, "Connect to server…"))
            })
            .emit_clicked();
            assert_eq!(modal_layers(&overlay), 1, "the dialog opens");
            let address = find::<gtk::Entry>(&overlay, |entry| entry.has_css_class("form-control"));
            let pin = find::<gtk::CheckButton>(&overlay, |check| {
                check.label().as_deref() == Some("Pin to sidebar")
            });
            let connect = find::<gtk::Button>(&overlay, |button| {
                button.has_css_class("action-dialog-confirm")
            });
            address.set_text("smb://unreachable.invalid/share");
            pin.set_active(true);
            let clicked = Instant::now();
            connect.emit_clicked();

            assert_eq!(
                modal_layers(&overlay),
                1,
                "the dialog stays while connecting"
            );
            assert!(!connect.is_sensitive() && !address.is_sensitive() && !pin.is_sensitive());
            let spinner = || {
                find::<gtk::Spinner>(&overlay, |spinner| {
                    spinner.has_css_class("action-dialog-loading")
                })
            };
            assert!(spinner().is_visible() && spinner().is_spinning());

            wait_until(|| connect.is_sensitive(), "connecting to fail");
            assert!(
                clicked.elapsed() >= super::super::network_location::MIN_CONNECTING,
                "an instant failure still reads as an attempt"
            );
            assert_eq!(
                modal_layers(&overlay),
                1,
                "the failure is shown in the dialog, not a second one"
            );
            assert!(address.is_sensitive() && pin.is_sensitive());
            assert!(!spinner().is_visible());
            assert!(address.has_css_class("error"));
            let error =
                find::<gtk::Label>(&overlay, |label| label.has_css_class("form-field-error"));
            assert!(error.is_visible() && !error.text().is_empty());
            assert_eq!(saved_pins(), pins_before);
            assert_ne!(
                view.browser().active_location(),
                Some(Location::uri("smb://unreachable.invalid/share"))
            );

            let folder = tempfile::tempdir().expect("folder to connect to");
            let opened = Location::local(folder.path());
            address.set_text(&folder.path().to_string_lossy());
            connect.emit_clicked();
            wait_until(
                || modal_layers(&overlay) == 0,
                "the dialog to close once the location opens",
            );
            assert_eq!(view.browser().active_location(), Some(opened.clone()));
            assert!(
                saved_pins().iter().any(|(location, _)| *location == opened),
                "the retried location is pinned"
            );
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

#[test]
fn an_empty_pinned_section_shows_only_while_files_are_dragged_over_the_sidebar() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::an_empty_pinned_section_shows_only_while_files_are_dragged_over_the_sidebar",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            save_pins(&[]);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let window = gtk::Window::builder().child(&sidebar.widget).build();
            window.present();
            let pinned_shown = || shows_label(&sidebar.widget, "Pinned");

            assert!(!pinned_shown(), "nothing pinned, so no Pinned section");
            sidebar.state.set_file_drag_over(true);
            assert!(pinned_shown(), "a file drag reveals the pin drop target");
            sidebar.state.rebuild();
            assert!(
                pinned_shown(),
                "a rebuild during the drag keeps it revealed"
            );
            sidebar.state.set_file_drag_over(false);
            assert!(!pinned_shown(), "leaving the sidebar hides it again");
            sidebar.state.rebuild();
            assert!(!pinned_shown(), "a rebuild without a drag keeps it hidden");
            sidebar.state.set_rail(true);
            sidebar.state.set_file_drag_over(true);
            assert!(!pinned_shown(), "the rail hides the title during a drag");
            assert!(
                shows_class(sidebar.widget.upcast_ref(), "sidebar-pin-gap"),
                "the rail keeps the pin drop target during a drag"
            );
            sidebar.state.set_file_drag_over(false);
            sidebar.state.set_rail(false);
            assert!(!pinned_shown(), "leaving the rail keeps it hidden");

            sidebar
                .state
                .pin_location(Location::local("/pinned/folder"), "Folder".to_owned());
            wait_until(|| shows_label(&sidebar.widget, "Folder"), "the new pin");
            assert!(pinned_shown(), "a section with pins always shows");
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}

#[test]
fn devices_item_count_ignores_the_dividers_between_drives() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::devices_item_count_ignores_the_dividers_between_drives",
        || {
            PreferenceManager::seed_saved_preferences_for_test();
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let section = sidebar.state.append_devices_section();
            let append_row = |name| {
                sidebar
                    .state
                    .append_sidebar_row(&sidebar_button(crate::assets::icons::HARD_DRIVE, name));
            };
            append_row("First partition");
            append_row("Second partition");
            sidebar.state.append_drive_separator();
            append_row("Other drive");

            assert_eq!(section.collect_rows(&sidebar.state.widget), 3);
            view.browser().clear_observer();
            sidebar.disconnect();
        },
    );
}

#[test]
fn sidebar_trash_refuses_dropped_web_addresses() {
    for (sources, accepted) in [
        (vec![Location::local("/fixture/notes.txt")], true),
        (vec![Location::uri("sftp://host.example/notes.txt")], true),
        (vec![Location::uri("https://example.com/page")], false),
        (
            vec![
                Location::local("/fixture/notes.txt"),
                Location::uri("HTTP://example.com/image.png"),
            ],
            false,
        ),
    ] {
        assert_eq!(
            crate::ui::browser::BrowserView::can_trash_file_drop(&sources),
            accepted,
            "{sources:?}"
        );
    }
}

#[test]
fn sidebar_reorders_only_distinct_rows_in_the_same_section() {
    for (source, target, accepts) in [
        ("trash", "home", true),
        ("home", "trash", true),
        ("pinned:0", "pinned:1", true),
        ("pinned:1", "pinned:0", true),
        ("home", "home", false),
        ("pinned:0", "pinned:0", false),
        ("home", "pinned:0", false),
        ("pinned:0", "home", false),
        ("not-a-place", "home", false),
        ("pinned:invalid", "pinned:0", false),
    ] {
        assert_eq!(
            sidebar_reorder_matches(source, target),
            accepts,
            "{source} -> {target}"
        );
    }
}

#[test]
fn network_share_locations_are_recognised_by_scheme() {
    for (uri, share) in [
        ("smb://server/share/", true),
        ("SFTP://user@host/", true),
        ("ftp://host/", true),
        ("davs://host/remote.php/", true),
        ("trash:///", false),
        ("admin:///etc/", false),
        ("mtp://phone/", false),
    ] {
        assert_eq!(
            super::super::sidebar_devices::is_network_share(&Location::uri(uri)),
            share,
            "{uri}"
        );
    }
    assert!(!super::super::sidebar_devices::is_network_share(
        &Location::local("/run/media/disk")
    ));
}

fn pin(path: &str, name: &str) -> (Location, String) {
    (Location::local(path), name.to_owned())
}

#[test]
fn pin_locations_at_inserts_at_specified_indices_with_their_display_names() {
    let mut places = vec![pin("/pinned/a", "A"), pin("/pinned/b", "B")];
    for (folder, index) in [
        (pin("/pinned/first", "First"), 0),
        (pin("/pinned/middle", "Middle"), 2),
        (pin("/pinned/last", "Last"), 99),
    ] {
        assert!(pin_locations_at(&mut places, &[folder], index));
    }
    assert_eq!(
        places,
        vec![
            pin("/pinned/first", "First"),
            pin("/pinned/a", "A"),
            pin("/pinned/middle", "Middle"),
            pin("/pinned/b", "B"),
            pin("/pinned/last", "Last"),
        ]
    );
}

#[test]
fn pin_locations_at_skips_existing_and_standard_places_without_reordering() {
    let original = vec![
        pin("/pinned/a", "A"),
        pin("/pinned/b", "B"),
        pin("/pinned/c", "C"),
    ];
    let home = (Location::local(gtk::glib::home_dir()), "Home".to_owned());
    for sources in [vec![pin("/pinned/b", "Renamed")], vec![home]] {
        let mut places = original.clone();
        assert!(!pin_locations_at(&mut places, &sources, 0));
        assert_eq!(places, original);
    }
}

#[test]
fn pin_locations_at_multi_folder_drag_preserves_selection_order_and_skips_duplicates() {
    let mut places = vec![pin("/pinned/a", "A"), pin("/pinned/b", "B")];

    let changed = pin_locations_at(
        &mut places,
        &[
            pin("/pinned/new_1", "New 1"),
            pin("/pinned/a", "A"),
            pin("/pinned/new_1", "New 1"),
            pin("/pinned/new_2", "New 2"),
        ],
        1,
    );
    assert!(changed);
    assert_eq!(
        places,
        vec![
            pin("/pinned/a", "A"),
            pin("/pinned/new_1", "New 1"),
            pin("/pinned/new_2", "New 2"),
            pin("/pinned/b", "B"),
        ]
    );
}

#[test]
fn a_gap_falls_back_to_its_surviving_neighbour_and_never_jumps_to_the_end() {
    let places = vec![pin("/pinned/a", "A"), pin("/pinned/b", "B")];
    let a = Location::local("/pinned/a");
    let b = Location::local("/pinned/b");
    let gone = Location::local("/pinned/unpinned-elsewhere");
    for (gap, expected) in [
        ((Some(&a), Some(&b)), Some(1)),
        ((Some(&a), Some(&gone)), Some(1)),
        ((Some(&gone), Some(&b)), Some(1)),
        ((None, Some(&gone)), None),
        ((Some(&gone), Some(&gone)), None),
        ((Some(&gone), None), Some(2)),
        ((None, None), Some(2)),
    ] {
        assert_eq!(pin_gap_index(&places, gap), expected, "{gap:?}");
    }
}

#[test]
fn moving_a_pin_into_an_adjacent_gap_is_a_noop() {
    let original = vec![pin("/a", "A"), pin("/b", "B"), pin("/c", "C")];
    for (source, index, expected) in [
        (1, 1, None),
        (1, 2, None),
        (1, 0, Some(["B", "A", "C"])),
        (0, 3, Some(["B", "C", "A"])),
        (2, 1, Some(["A", "C", "B"])),
    ] {
        let mut places = original.clone();
        assert_eq!(
            move_pinned_place(&mut places, source, index),
            expected.is_some()
        );
        let names = places
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            expected.unwrap_or(["A", "B", "C"]),
            "{source} -> {index}"
        );
    }
}

#[test]
fn pinning_merges_latest_bookmarks_and_persists_aliases_in_selection_order() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::pinning_merges_latest_bookmarks_and_persists_aliases_in_selection_order",
        || {
            use crate::{
                storage::writer,
                test_support::{save_pins, saved_pins},
            };
            use std::{cell::Cell, rc::Rc};
            fn finished(start: impl FnOnce(Rc<Cell<Option<bool>>>)) -> bool {
                let outcome = Rc::new(Cell::new(None));
                start(outcome.clone());
                writer::settle();
                outcome.get().expect("pin edit finished")
            }
            PreferenceManager::seed_saved_preferences_for_test();
            let initial = vec![
                (Location::uri("sftp://host/anchor"), "Anchor".to_owned()),
                (Location::local("/pinned/last"), "Last".to_owned()),
            ];
            save_pins(&initial);
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let mut external = initial.clone();
            external.insert(0, (Location::local("/external/pin"), "External".to_owned()));
            save_pins(&external);
            let folders = [
                (Location::local("/mount/folder"), "Mounted".to_owned()),
                (Location::local("/aliases/folder"), "Alias".to_owned()),
                initial[0].clone(),
                (Location::local("/mount/folder"), "Mounted".to_owned()),
            ];
            let locations = folders.clone().map(|(location, _)| location);
            let held = writer::hold();
            let outcome = Rc::new(Cell::new(None));
            let reported = outcome.clone();
            sidebar
                .state
                .pin_folders_into(&folders, (None, Some(&initial[0].0)), move |changed| {
                    reported.set(Some(changed));
                });
            for _ in 0..20 {
                gtk::glib::MainContext::default().iteration(false);
            }
            assert_eq!(outcome.get(), None);
            assert_eq!(saved_pins(), external);
            assert_eq!(*sidebar.state.pinned_places.borrow(), initial);
            drop(held);
            writer::settle();
            assert_eq!(outcome.get(), Some(true));
            external.splice(1..1, folders[..2].iter().cloned());
            assert_eq!(saved_pins(), external);
            assert_eq!(*sidebar.state.pinned_places.borrow(), external);
            assert!(!finished(|outcome| {
                sidebar.state.pin_folders_into(
                    &folders,
                    (Some(&initial[1].0), None),
                    move |changed| outcome.set(Some(changed)),
                );
            }));
            assert_eq!(saved_pins(), external);
            let later = (Location::local("/external/later"), "Later".to_owned());
            external.insert(0, later);
            save_pins(&external);
            assert!(finished(|outcome| {
                sidebar.state.reorder_pinned_into(
                    &locations[0],
                    (Some(&initial[0].0), Some(&initial[1].0)),
                    move |changed| outcome.set(Some(changed)),
                );
            }));
            let moved = external.remove(2);
            external.insert(4, moved);
            assert_eq!(saved_pins(), external);
            external.retain(|(location, _)| location != &locations[0]);
            save_pins(&external);
            assert!(!finished(|outcome| {
                sidebar.state.reorder_pinned_into(
                    &locations[0],
                    (Some(&initial[1].0), None),
                    move |changed| outcome.set(Some(changed)),
                );
            }));
            assert_eq!(saved_pins(), external);
            view.browser().clear_observer();
            sidebar.disconnect();
        },
    );
}

#[test]
fn an_unmounted_drive_shows_an_empty_bar_that_says_so() {
    crate::test_support::gtk_test(
        "ui::window::tests::sidebar::an_unmounted_drive_shows_an_empty_bar_that_says_so",
        || {
            let row = sidebar_button(crate::assets::icons::HARD_DRIVE, "1.0 TB Volume");
            super::super::sidebar_rows::attach_unmounted_bar(&row);
            let bar = find::<gtk::LevelBar>(&row, |bar| bar.has_css_class("sidebar-usage"));
            assert!(bar.is_visible() && bar.value() == 0.0, "an empty bar");
            assert!(bar.has_css_class("unmounted"));
            let text = find::<gtk::Label>(&row, |label| label.has_css_class("sidebar-usage-text"));
            assert_eq!(text.label(), "Not mounted");
            let name = super::super::sidebar_rows::row_name_label(&row).expect("name label");
            assert_eq!(name.label(), "1.0 TB Volume", "the name stays");
        },
    );
}

#[test]
fn projects_are_listed_and_each_row_opens_its_own_page_with_notes_that_save() {
    gtk_test_with_env(
        "ui::window::tests::sidebar::projects_are_listed_and_each_row_opens_its_own_page_with_notes_that_save",
        [("GIO_USE_VFS", "local")],
        || {
            let view = browser_for_window();
            let sidebar = build_sidebar(view.clone(), PreferenceManager::shared(), false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&sidebar.widget);
            content.append(&view.widget());
            let window = gtk::Window::builder().child(&content).build();
            window.present();

            let [site, taxes] = ["Site", "Taxes"].map(|name| {
                crate::services::projects::Project::new(
                    name.to_owned(),
                    "blue".to_owned(),
                    String::new(),
                )
            });
            let pages = [&site, &taxes].map(|project| project.location().expect("page"));
            gtk::glib::spawn_future_local(crate::ui::projects::change(move |projects| {
                projects.extend([site, taxes]);
            }));
            let row = |page: &Location| {
                sidebar
                    .state
                    .place_rows
                    .borrow()
                    .iter()
                    .find(|(candidate, _)| candidate == page)
                    .map(|(_, row)| row.clone())
            };
            wait_until(|| row(&pages[1]).is_some(), "the Projects section");

            let notes = || {
                descendants(&view.widget())
                    .into_iter()
                    .find_map(|widget| widget.downcast::<gtk::TextView>().ok())
            };
            row(&pages[0]).expect("Site row").emit_clicked();
            wait_until(|| notes().is_some(), "the first project's page");
            assert!(find_label(&view.widget(), "Site"));
            notes().expect("notes").buffer().set_text("Ship on Friday");

            row(&pages[1]).expect("Taxes row").emit_clicked();
            wait_until(
                || view.browser().active_location().as_ref() == Some(&pages[1]),
                "the second project's page",
            );
            wait_until(
                || notes().is_some_and(|notes| notes.buffer().char_count() == 0),
                "the page to change with the project",
            );
            let id = pages[0].project_id().expect("id").to_owned();
            wait_until(
                || {
                    crate::ui::projects::find(&id)
                        .is_some_and(|project| project.notes == "Ship on Friday")
                },
                "notes to be saved on leaving the page",
            );
            view.browser().clear_observer();
            sidebar.disconnect();
            window.destroy();
        },
    );
}
