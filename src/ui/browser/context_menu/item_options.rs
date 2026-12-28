// SPDX-License-Identifier: MIT

use super::ITEM_CONTEXT_SUMMARY_MAX_CHARS;
use super::options::{item_context_danger_option, item_context_option, submenu_row};
use crate::assets::icons;
use crate::ui::menu_rows::{LeftOut, RowName};
use crate::ui::shortcut_reference::ContextHint;
use gtk::prelude::*;

fn separator() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}

fn danger_option(icon: &str, label: &str, hint: ContextHint) -> gtk::Button {
    let option = item_context_danger_option(icon, label, hint);
    option.add_css_class("danger");
    option
}

fn append_all(container: &gtk::Box, widgets: &[&gtk::Widget]) {
    for widget in widgets {
        container.append(*widget);
    }
}

/// Plain creation rows; the new item is a sibling of the clicked entry.
pub(super) struct CreationOptions {
    pub(super) container: gtk::Box,
    pub(super) new_folder: gtk::Button,
    pub(super) new_file: gtk::Button,
}

impl CreationOptions {
    fn build() -> Self {
        let options = Self {
            container: gtk::Box::new(gtk::Orientation::Vertical, 0),
            new_folder: item_context_option(
                icons::FOLDER_PLUS,
                "New Folder",
                ContextHint::NewFolder,
            ),
            new_file: item_context_option(icons::FILE_PLUS, "New File", ContextHint::None),
        };
        append_all(
            &options.container,
            &[
                options.new_folder.upcast_ref(),
                options.new_file.upcast_ref(),
                separator().upcast_ref(),
            ],
        );
        options
    }
}

/// "Open in…" with its New Tab and New Window entries.
pub(super) struct OpenInRow {
    pub(super) row: gtk::Box,
    pub(super) tab: gtk::Button,
    pub(super) window: gtk::Button,
}

impl OpenInRow {
    fn build() -> Self {
        let open_in = item_context_option(icons::EXTERNAL_LINK, "Open in…", ContextHint::None);
        let tab = item_context_option(icons::PLUS, "New Tab", ContextHint::OpenInNewTab);
        let window = item_context_option(
            icons::APP_WINDOW,
            "New Window",
            ContextHint::OpenInNewWindow,
        );
        let row = submenu_row(&open_in, &[&tab, &window]);
        Self { row, tab, window }
    }
}

/// "Colour tag" with one entry per colour; each adds or removes its colour.
pub(super) struct ColourTagRow {
    pub(super) row: gtk::Box,
    pub(super) colours: [(crate::ui::tag_colours::TagColour, gtk::Button); 7],
}

impl ColourTagRow {
    fn build() -> Self {
        let header = item_context_option(icons::TAG, "Colour tag", ContextHint::None);
        let colours = crate::ui::tag_colours::TagColour::ALL.map(|colour| {
            let button = item_context_option(icons::TAG_DOT, colour.name(), ContextHint::None);
            button.add_css_class(&format!("tag-option-{}", colour.id()));
            (colour, button)
        });
        let entries: Vec<&gtk::Button> = colours.iter().map(|(_, button)| button).collect();
        let row = submenu_row(&header, &entries);
        Self { row, colours }
    }
}

/// What can be done with a picture or a page: all hidden unless they apply.
pub(super) struct PictureRows {
    pub(super) rotate_left: gtk::Button,
    pub(super) rotate_right: gtk::Button,
    pub(super) wallpaper: gtk::Button,
    pub(super) print: gtk::Button,
}

impl PictureRows {
    fn build() -> Self {
        Self {
            rotate_left: item_context_option(icons::ROTATE_CCW, "Rotate Left", ContextHint::None),
            rotate_right: item_context_option(icons::ROTATE_CW, "Rotate Right", ContextHint::None),
            wallpaper: item_context_option(icons::MONITOR, "Set as Wallpaper", ContextHint::None),
            print: item_context_option(icons::PRINTER, "Print…", ContextHint::None),
        }
    }
}

/// "More" with the rarer rows, so the menu itself stays short.
pub(super) struct MoreRow {
    pub(super) row: gtk::Box,
    pub(super) shelf: gtk::Button,
    pub(super) group: gtk::Button,
    pub(super) duplicate: gtk::Button,
    pub(super) create_link: gtk::Button,
    pub(super) recognize_text: gtk::Button,
    pub(super) picture: PictureRows,
    pub(super) pin: gtk::Button,
    pub(super) colour_tag: ColourTagRow,
    pub(super) customize: gtk::Button,
    pub(super) share: gtk::Button,
    pub(super) history: gtk::Button,
    pub(super) file_types: gtk::Button,
    pub(super) in_use: gtk::Button,
    pub(super) keep_some_days: gtk::Button,
    pub(super) keep_for_good: gtk::Button,
    pub(super) versions: gtk::Button,
    pub(super) copy_name: gtk::Button,
}

impl MoreRow {
    fn build(copy_name: &str) -> Self {
        let header = item_context_option(icons::ELLIPSIS, "More", ContextHint::None);
        let group = item_context_option(
            icons::FOLDER_PLUS,
            "New Folder with Selection",
            ContextHint::None,
        );
        let shelf = item_context_option(icons::BOX, "Add to Shelf", ContextHint::Shelf);
        let duplicate = item_context_option(icons::COPY_PLUS, "Duplicate", ContextHint::Duplicate);
        let create_link = item_context_option(icons::LINK, "Create Link", ContextHint::None);
        let recognize_text =
            item_context_option(icons::FILE_TYPE, "Recognize Text…", ContextHint::None);
        let picture = PictureRows::build();
        let pin = item_context_option(icons::PIN, "Pin to sidebar", ContextHint::Pin);
        let colour_tag = ColourTagRow::build();
        let customize = item_context_option(icons::PALETTE, "Customize…", ContextHint::None);
        let share = item_context_option(icons::NETWORK, "Share on Network…", ContextHint::None);
        let history = item_context_option(icons::GIT_COMMIT, "History…", ContextHint::None);
        let file_types =
            item_context_option(icons::FILE_TYPE, "Check File Types…", ContextHint::None);
        let keep_some_days =
            item_context_option(icons::CLOCK, "Keep for 7 days", ContextHint::None);
        let keep_for_good = item_context_option(icons::CLOCK, "Keep for good", ContextHint::None);
        let versions = item_context_option(icons::CLOCK, "Previous Versions…", ContextHint::None);
        let in_use =
            item_context_option(icons::APP_WINDOW, "What's using this?", ContextHint::None);
        let copy_name = item_context_option(icons::FILE_TYPE, copy_name, ContextHint::None);
        let divider = separator();
        let entries: [&gtk::Widget; 21] = [
            shelf.upcast_ref(),
            group.upcast_ref(),
            duplicate.upcast_ref(),
            create_link.upcast_ref(),
            copy_name.upcast_ref(),
            divider.upcast_ref(),
            pin.upcast_ref(),
            colour_tag.row.upcast_ref(),
            customize.upcast_ref(),
            share.upcast_ref(),
            history.upcast_ref(),
            file_types.upcast_ref(),
            in_use.upcast_ref(),
            keep_some_days.upcast_ref(),
            keep_for_good.upcast_ref(),
            versions.upcast_ref(),
            picture.rotate_left.upcast_ref(),
            picture.rotate_right.upcast_ref(),
            picture.wallpaper.upcast_ref(),
            picture.print.upcast_ref(),
            recognize_text.upcast_ref(),
        ];
        Self {
            row: submenu_row(&header, &entries),
            shelf,
            group,
            duplicate,
            create_link,
            recognize_text,
            picture,
            pin,
            colour_tag,
            customize,
            share,
            history,
            file_types,
            in_use,
            keep_some_days,
            keep_for_good,
            versions,
            copy_name,
        }
    }

    fn choosable(&self) -> [(RowName, &gtk::Widget); 20] {
        [
            ("Add to Shelf", self.shelf.upcast_ref()),
            ("New Folder with Selection", self.group.upcast_ref()),
            ("Duplicate", self.duplicate.upcast_ref()),
            ("Create Link", self.create_link.upcast_ref()),
            ("Copy name", self.copy_name.upcast_ref()),
            ("Pin to sidebar", self.pin.upcast_ref()),
            ("Colour tag", self.colour_tag.row.upcast_ref()),
            ("Customize…", self.customize.upcast_ref()),
            ("Share on Network…", self.share.upcast_ref()),
            ("History…", self.history.upcast_ref()),
            ("Check File Types…", self.file_types.upcast_ref()),
            ("What's using this?", self.in_use.upcast_ref()),
            ("Previous Versions…", self.versions.upcast_ref()),
            ("Keep for 7 days", self.keep_some_days.upcast_ref()),
            ("Keep for 7 days", self.keep_for_good.upcast_ref()),
            ("Rotate Left", self.picture.rotate_left.upcast_ref()),
            ("Rotate Right", self.picture.rotate_right.upcast_ref()),
            ("Set as Wallpaper", self.picture.wallpaper.upcast_ref()),
            ("Print…", self.picture.print.upcast_ref()),
            ("Recognize Text…", self.recognize_text.upcast_ref()),
        ]
    }
}

/// The trailing delete rows; in Trash the first one already deletes permanently.
pub(super) struct DeleteOptions {
    pub(super) trash: gtk::Button,
    pub(super) permanent: gtk::Button,
    pub(super) without_trash: gtk::Button,
}

impl DeleteOptions {
    fn build(in_trash: bool) -> Self {
        let trash = if in_trash {
            danger_option(icons::CIRCLE_X, "Permanently delete", ContextHint::Trash)
        } else {
            item_context_option(icons::TRASH, "Move to Trash", ContextHint::Trash)
        };
        Self {
            trash,
            permanent: danger_option(
                icons::CIRCLE_X,
                "Permanently delete",
                ContextHint::PermanentDelete,
            ),
            without_trash: danger_option(
                icons::CIRCLE_X,
                "Delete without Trash",
                ContextHint::PermanentDelete,
            ),
        }
    }

    fn append_to(&self, container: &gtk::Box) {
        append_all(
            container,
            &[
                self.trash.upcast_ref(),
                self.permanent.upcast_ref(),
                self.without_trash.upcast_ref(),
            ],
        );
    }
}

pub(super) struct ItemHeader {
    pub(super) header: gtk::Box,
    pub(super) heading: gtk::Label,
    pub(super) summary: gtk::Label,
}

fn header_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_max_width_chars(ITEM_CONTEXT_SUMMARY_MAX_CHARS);
    label.set_xalign(0.0);
    label
}

impl ItemHeader {
    fn build() -> Self {
        let header = gtk::Box::new(gtk::Orientation::Vertical, 2);
        header.add_css_class("item-context-header");
        let heading = header_label("item-context-title");
        let summary = header_label("item-context-summary");
        header.append(&heading);
        header.append(&summary);
        Self {
            header,
            heading,
            summary,
        }
    }
}

/// The opening rows shown above the clipboard rows for a single item.
pub(super) struct SingleOpenOptions {
    pub(super) container: gtk::Box,
    pub(super) open: gtk::Button,
    pub(super) open_with: gtk::Button,
    pub(super) preview: gtk::Button,
    pub(super) open_file_location: gtk::Button,
    pub(super) run: gtk::Button,
    pub(super) install_app: gtk::Button,
    pub(super) uninstall_app: gtk::Button,
    pub(super) open_terminal: gtk::Button,
    pub(super) open_in: OpenInRow,
    pub(super) restore: gtk::Button,
    pub(super) remove_from_recent: gtk::Button,
    pub(super) mount: gtk::Button,
    pub(super) extract: gtk::Button,
    pub(super) extract_to: gtk::Button,
}

fn remove_from_recent_option(in_recent: bool) -> gtk::Button {
    let option = item_context_option(
        icons::CLOCK,
        "Remove from Recent",
        ContextHint::RemoveFromRecent,
    );
    option.set_visible(in_recent);
    option
}

fn restore_option(label: &str, in_trash: bool) -> gtk::Button {
    let option = item_context_option(icons::UNDO_2, label, ContextHint::Restore);
    option.set_visible(in_trash);
    option
}

impl SingleOpenOptions {
    fn build(in_trash: bool, in_recent: bool) -> Self {
        let options = Self {
            container: gtk::Box::new(gtk::Orientation::Vertical, 0),
            open: item_context_option(icons::EXTERNAL_LINK, "Open", ContextHint::Open),
            open_with: item_context_option(icons::APP_WINDOW, "Open With…", ContextHint::None),
            preview: item_context_option(icons::EYE, "Quick preview", ContextHint::Preview),
            open_file_location: item_context_option(
                icons::FOLDER_OPEN,
                "Open file location",
                ContextHint::None,
            ),
            run: item_context_option(icons::PLAY, "Run", ContextHint::None),
            install_app: item_context_option(
                icons::PACKAGE_PLUS,
                "Install app…",
                ContextHint::None,
            ),
            uninstall_app: item_context_option(icons::TRASH, "Uninstall app…", ContextHint::None),
            open_terminal: item_context_option(
                icons::TERMINAL,
                "Open in Terminal",
                ContextHint::Terminal,
            ),
            open_in: OpenInRow::build(),
            restore: restore_option("Restore", in_trash),
            remove_from_recent: remove_from_recent_option(in_recent),
            mount: item_context_option(icons::DISC, "Mount", ContextHint::None),
            extract: item_context_option(icons::PACKAGE_OPEN, "Extract here", ContextHint::None),
            extract_to: item_context_option(
                icons::FOLDER_ARCHIVE,
                "Extract to…",
                ContextHint::None,
            ),
        };
        append_all(
            &options.container,
            &[
                options.open.upcast_ref(),
                options.open_with.upcast_ref(),
                options.preview.upcast_ref(),
                options.open_file_location.upcast_ref(),
                options.run.upcast_ref(),
                options.install_app.upcast_ref(),
                options.uninstall_app.upcast_ref(),
                options.open_terminal.upcast_ref(),
                options.open_in.row.upcast_ref(),
                options.restore.upcast_ref(),
                options.remove_from_recent.upcast_ref(),
                options.mount.upcast_ref(),
                options.extract.upcast_ref(),
                options.extract_to.upcast_ref(),
            ],
        );
        options
    }
}

/// Clipboard, transfer, and item rows for a single item.
pub(super) struct SingleEditOptions {
    pub(super) container: gtk::Box,
    pub(super) cut: gtk::Button,
    pub(super) copy: gtk::Button,
    pub(super) rename: gtk::Button,
    pub(super) move_to: gtk::Button,
    pub(super) copy_to: gtk::Button,
    pub(super) compress: gtk::Button,
    pub(super) more: MoreRow,
    pub(super) copy_path: gtk::Button,
    pub(super) properties: gtk::Button,
    pub(super) delete: DeleteOptions,
}

fn cut_option() -> gtk::Button {
    item_context_option(icons::SCISSORS, "Cut", ContextHint::Cut)
}

fn copy_option() -> gtk::Button {
    item_context_option(icons::COPY, "Copy", ContextHint::Copy)
}

fn move_to_option() -> gtk::Button {
    item_context_option(icons::FOLDER_INPUT, "Move to…", ContextHint::MoveTo)
}

fn copy_to_option() -> gtk::Button {
    item_context_option(icons::FOLDER_OUTPUT, "Copy to…", ContextHint::CopyTo)
}

fn compress_option() -> gtk::Button {
    item_context_option(icons::PACKAGE_PLUS, "Compress…", ContextHint::None)
}

fn properties_option() -> gtk::Button {
    item_context_option(icons::INFO, "Properties", ContextHint::Properties)
}

impl SingleEditOptions {
    fn build(in_trash: bool) -> Self {
        let options = Self {
            container: gtk::Box::new(gtk::Orientation::Vertical, 0),
            cut: cut_option(),
            copy: copy_option(),
            rename: item_context_option(icons::PENCIL, "Rename", ContextHint::Rename),
            move_to: move_to_option(),
            copy_to: copy_to_option(),
            compress: compress_option(),
            copy_path: item_context_option(icons::ROUTE, "Copy path", ContextHint::CopyPath),
            more: MoreRow::build("Copy name"),
            properties: properties_option(),
            delete: DeleteOptions::build(in_trash),
        };
        append_all(
            &options.container,
            &[
                options.cut.upcast_ref(),
                options.copy.upcast_ref(),
                options.rename.upcast_ref(),
                separator().upcast_ref(),
                options.move_to.upcast_ref(),
                options.copy_to.upcast_ref(),
                separator().upcast_ref(),
                options.compress.upcast_ref(),
                separator().upcast_ref(),
                options.copy_path.upcast_ref(),
                options.properties.upcast_ref(),
                options.more.row.upcast_ref(),
                separator().upcast_ref(),
            ],
        );
        options.delete.append_to(&options.container);
        options
    }
}

/// The opening rows shown above the clipboard rows for several items.
pub(super) struct MultipleOpenOptions {
    pub(super) container: gtk::Box,
    pub(super) open: gtk::Button,
    pub(super) open_with: gtk::Button,
    pub(super) open_in: OpenInRow,
    pub(super) restore: gtk::Button,
    pub(super) remove_from_recent: gtk::Button,
}

impl MultipleOpenOptions {
    fn build(in_trash: bool, in_recent: bool) -> Self {
        let options = Self {
            container: gtk::Box::new(gtk::Orientation::Vertical, 0),
            open: item_context_option(icons::EXTERNAL_LINK, "Open", ContextHint::Open),
            open_with: item_context_option(icons::APP_WINDOW, "Open With…", ContextHint::None),
            open_in: OpenInRow::build(),
            restore: restore_option("Restore items", in_trash),
            remove_from_recent: remove_from_recent_option(in_recent),
        };
        append_all(
            &options.container,
            &[
                options.open.upcast_ref(),
                options.open_with.upcast_ref(),
                options.open_in.row.upcast_ref(),
                options.restore.upcast_ref(),
                options.remove_from_recent.upcast_ref(),
            ],
        );
        options
    }
}

/// Clipboard, transfer, and item rows for several items.
pub(super) struct MultipleEditOptions {
    pub(super) container: gtk::Box,
    pub(super) cut: gtk::Button,
    pub(super) copy: gtk::Button,
    pub(super) rename: gtk::Button,
    pub(super) move_to: gtk::Button,
    pub(super) copy_to: gtk::Button,
    pub(super) compress: gtk::Button,
    pub(super) compare: gtk::Button,
    pub(super) compare_folders: gtk::Button,
    pub(super) more: MoreRow,
    pub(super) copy_paths: gtk::Button,
    pub(super) properties: gtk::Button,
    pub(super) delete: DeleteOptions,
}

impl MultipleEditOptions {
    fn build(in_trash: bool) -> Self {
        let options = Self {
            container: gtk::Box::new(gtk::Orientation::Vertical, 0),
            cut: cut_option(),
            copy: copy_option(),
            rename: item_context_option(icons::PENCIL, "Rename", ContextHint::Rename),
            move_to: move_to_option(),
            copy_to: copy_to_option(),
            compress: compress_option(),
            compare: item_context_option(icons::SCALE, "Compare Files", ContextHint::None),
            compare_folders: item_context_option(
                icons::SCALE,
                "Compare Folders",
                ContextHint::None,
            ),
            copy_paths: item_context_option(icons::ROUTE, "Copy paths", ContextHint::CopyPaths),
            more: MoreRow::build("Copy names"),
            properties: properties_option(),
            delete: DeleteOptions::build(in_trash),
        };
        append_all(
            &options.container,
            &[
                options.cut.upcast_ref(),
                options.copy.upcast_ref(),
                options.rename.upcast_ref(),
                separator().upcast_ref(),
                options.move_to.upcast_ref(),
                options.copy_to.upcast_ref(),
                separator().upcast_ref(),
                options.compress.upcast_ref(),
                options.compare.upcast_ref(),
                options.compare_folders.upcast_ref(),
                separator().upcast_ref(),
                options.copy_paths.upcast_ref(),
                options.properties.upcast_ref(),
                options.more.row.upcast_ref(),
                separator().upcast_ref(),
            ],
        );
        options.delete.append_to(&options.container);
        options.container.set_visible(false);
        options
    }
}

/// Every row of the item context menu, grouped as the menu shows them.
pub(super) struct ItemMenuOptions {
    pub(super) content: gtk::Box,
    pub(super) remaining: gtk::Box,
    pub(super) header: ItemHeader,
    pub(super) creation: CreationOptions,
    pub(super) single_open: SingleOpenOptions,
    pub(super) single: SingleEditOptions,
    pub(super) multiple_open: MultipleOpenOptions,
    pub(super) multiple: MultipleEditOptions,
    pub(super) in_trash: bool,
    pub(super) in_recent: bool,
    pub(super) left_out: LeftOut,
}

fn item_menu_box() -> gtk::Box {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.add_css_class("item-context-menu");
    container
}

impl ItemMenuOptions {
    pub(super) fn build(in_trash: bool, in_recent: bool) -> Self {
        let options = Self {
            content: item_menu_box(),
            remaining: item_menu_box(),
            header: ItemHeader::build(),
            creation: CreationOptions::build(),
            single_open: SingleOpenOptions::build(in_trash, in_recent),
            single: SingleEditOptions::build(in_trash),
            multiple_open: MultipleOpenOptions::build(in_trash, in_recent),
            multiple: MultipleEditOptions::build(in_trash),
            in_trash,
            in_recent,
            left_out: LeftOut::default(),
        };
        // Each edit group's visibility drives its open group above.
        for (edit, open) in [
            (&options.single.container, &options.single_open.container),
            (
                &options.multiple.container,
                &options.multiple_open.container,
            ),
        ] {
            edit.bind_property("visible", open, "visible")
                .sync_create()
                .build();
        }
        options.content.append(&options.creation.container);
        options.content.append(&options.single_open.container);
        options.remaining.append(&options.single.container);
        options.content.append(&options.multiple_open.container);
        options.remaining.append(&options.multiple.container);
        options
    }
    /// Hides what the user left out in Settings.
    pub(super) fn leave_out(&self) {
        let (open, several_open) = (&self.single_open, &self.multiple_open);
        let (single, multiple) = (&self.single, &self.multiple);
        let mut rows: Vec<(RowName, &gtk::Widget)> = vec![
            ("New Folder", self.creation.new_folder.upcast_ref()),
            ("New File", self.creation.new_file.upcast_ref()),
            ("Open With…", open.open_with.upcast_ref()),
            ("Open With…", several_open.open_with.upcast_ref()),
            ("Quick preview", open.preview.upcast_ref()),
            ("Open in Terminal", open.open_terminal.upcast_ref()),
            ("Open in…", open.open_in.row.upcast_ref()),
            ("Open in…", several_open.open_in.row.upcast_ref()),
            ("Compare Files", multiple.compare.upcast_ref()),
            ("Compare Folders", multiple.compare_folders.upcast_ref()),
        ];
        for (name, one, several) in [
            ("Cut", &single.cut, &multiple.cut),
            ("Copy", &single.copy, &multiple.copy),
            ("Rename", &single.rename, &multiple.rename),
            ("Move to…", &single.move_to, &multiple.move_to),
            ("Copy to…", &single.copy_to, &multiple.copy_to),
            ("Compress…", &single.compress, &multiple.compress),
            ("Copy path", &single.copy_path, &multiple.copy_paths),
            ("Properties", &single.properties, &multiple.properties),
        ] {
            rows.push((name, one.upcast_ref()));
            rows.push((name, several.upcast_ref()));
        }
        rows.extend(single.more.choosable());
        rows.extend(multiple.more.choosable());
        self.left_out.hide(&rows);
        for more in [&single.more, &multiple.more] {
            let any = more.choosable().iter().any(|(_, row)| row.get_visible());
            more.row.set_visible(any);
        }
    }
}
