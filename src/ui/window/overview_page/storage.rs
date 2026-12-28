// SPDX-License-Identifier: MIT

//! The drives: how much is free, how that moved, and what takes the rest.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::prelude::*;

use super::{
    Page, day_name,
    free_line::free_line,
    parts::{self, bar, button, clear, label, link, note, primary},
    today,
};
use crate::{
    i18n::{self, tr},
    model::Location,
    services::drive_summary::{
        Baseline, Count, Day, Drive as SavedDrive, FileKind, Growth, KindUse,
    },
    ui::{
        accessibility,
        controls::segmented_control,
        drive_summary::{self, Mounted},
        settings::WrapRow,
        window::device_labels,
    },
    util::{DateDisplay, modified_date_for_seconds},
};

const SPACE_WIDTH: i32 = 272;
const FILL_WIDTH: i32 = 300;
const ROWS_SHOWN: usize = 5;
const NAME_CHARS: i32 = 16;
const LEAST_NAME_CHARS: i32 = 10;

pub(super) struct Storage {
    tabs: WrapRow,
    drive_tabs: RefCell<Vec<(PathBuf, gtk::ToggleButton)>>,
    space: gtk::Box,
    fill: gtk::Box,
    /// The title and the switch over the rows, there once a drive was counted.
    header: gtk::Box,
    /// Folders, then types.
    choices: Vec<gtk::ToggleButton>,
    rows: gtk::Box,
    message: gtk::Box,
    footer: gtk::Box,
    progress: RefCell<Option<gtk::Label>>,
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

impl Storage {
    pub(super) fn new(content: &gtk::Box) -> Self {
        let block = column(0);
        block.add_css_class("overview-storage");
        let tabs = WrapRow::new(4);
        tabs.add_css_class("overview-tabs");
        block.append(&tabs);

        let space = column(6);
        space.set_width_request(SPACE_WIDTH);
        let fill = column(10);
        fill.set_width_request(FILL_WIDTH);
        fill.set_hexpand(true);
        let (header, choices) = fill_header();
        let (rows, message, footer) = (column(2), column(8), column(4));
        for part in [&header, &message, &rows, &footer] {
            fill.append(part);
        }
        let halves = WrapRow::new(40).aligned_to_top();
        halves.add_css_class("overview-halves");
        halves.append(&space);
        halves.append(&fill);
        block.append(&halves);
        content.append(&block);
        Self {
            tabs,
            drive_tabs: RefCell::default(),
            space,
            fill,
            header,
            choices,
            rows,
            message,
            footer,
            progress: RefCell::default(),
        }
    }

    /// Another window may have chosen something else.
    fn show_choices(&self, chosen: &Path) {
        self.choices[usize::from(drive_summary::shows_kinds())].set_active(true);
        for (root, tab) in self.drive_tabs.borrow().iter() {
            if root == chosen {
                tab.set_active(true);
            }
        }
    }

    pub(super) fn show_progress(&self) {
        if let Some(progress) = self.progress.borrow().as_ref() {
            progress.set_text(&progress_text());
        }
    }
}

fn fill_header() -> (gtk::Box, Vec<gtk::ToggleButton>) {
    let header = parts::heading("What fills it");
    let (switch, choices) = segmented_control(
        &["Folders", "Types"],
        usize::from(drive_summary::shows_kinds()),
    );
    accessibility::set_label(&switch, &tr("What fills it"));
    choices[1].connect_toggled(|types| drive_summary::show_kinds(types.is_active()));
    header.append(&switch);
    (header, choices)
}

fn progress_text() -> String {
    rust_i18n::t!(
        "Counting… %{files} so far",
        files = i18n::count_u64("files", drive_summary::files_so_far())
    )
    .into_owned()
}

impl Page {
    pub(super) fn append_drive_tabs(self: &Rc<Self>) {
        let chosen = self.chosen_drive().to_path_buf();
        let mut first: Option<gtk::ToggleButton> = None;
        for drive in &self.drives {
            let name = label(&drive.name, "overview-tab-name");
            if let (Some(id), Some(sidebar)) = (&drive.label_id, self.sidebar.upgrade()) {
                let preferences = &sidebar.preference_manager;
                device_labels::bind_label_text(&name, preferences, id, &drive.name);
            }
            let tab = gtk::ToggleButton::builder()
                .child(&name)
                .has_frame(false)
                .active(drive.root == chosen)
                .build();
            tab.add_css_class("overview-tab");
            match &first {
                Some(first) => tab.set_group(Some(first)),
                None => first = Some(tab.clone()),
            }
            let root = drive.root.clone();
            tab.connect_toggled(move |tab| {
                if tab.is_active() {
                    drive_summary::choose(root.clone());
                    drive_summary::look_up(root.clone());
                }
            });
            self.storage.tabs.append(&tab);
            let mut tabs = self.storage.drive_tabs.borrow_mut();
            tabs.push((drive.root.clone(), tab));
        }
    }

    pub(super) fn show_storage(self: &Rc<Self>) {
        let root = self.chosen_drive().to_path_buf();
        self.storage.show_choices(&root);
        let mounted = drive_summary::mounted(&root);
        let drive = drive_summary::drive(&root).unwrap_or_default();
        clear(&self.storage.space);
        if let Some(mounted) = &mounted {
            show_space(&self.storage.space, mounted, &drive);
        }
        let had_focus = self.storage.fill.focus_child().is_some();
        self.show_fill(&root, mounted.as_ref(), &drive);
        if had_focus && self.storage.fill.focus_child().is_none() {
            self.storage
                .fill
                .child_focus(gtk::DirectionType::TabForward);
        }
    }

    fn show_fill(self: &Rc<Self>, root: &Path, mounted: Option<&Mounted>, drive: &SavedDrive) {
        let storage = &self.storage;
        clear(&storage.message);
        clear(&storage.rows);
        clear(&storage.footer);
        storage.progress.take();
        let count = drive.latest();
        storage.header.set_visible(count.is_some());
        let is_counting = drive_summary::counting().as_deref() == Some(root);
        if is_counting {
            self.show_counting();
        } else if drive_summary::has_failed(root) {
            self.show_failure(root);
        } else if mounted.is_none() || !drive_summary::is_loaded() {
            // The answer is on its way, and may be a count.
        } else if self.should_free_space(root, mounted) {
            self.show_clean_up_offer(root, count.is_some());
        } else if count.is_none() {
            self.show_first_offer(root);
        }
        if let Some(count) = count {
            self.show_rows(root, count, drive.baseline());
            self.show_footer(root, count, is_counting);
        }
    }

    /// Unused files are only looked for in the home folder.
    fn should_free_space(&self, root: &Path, mounted: Option<&Mounted>) -> bool {
        root == self.home_drive
            && self.offers_clean_up()
            && mounted.is_some_and(Mounted::is_nearly_full)
            && drive_summary::clean_up().is_none_or(|found| found.bytes > 0)
    }

    fn show_counting(self: &Rc<Self>) {
        let progress = note(&progress_text());
        let stop = button("Stop");
        stop.connect_clicked(|_| drive_summary::stop());
        self.storage.message.append(&progress);
        self.storage.message.append(&stop);
        self.storage.progress.replace(Some(progress));
    }

    fn show_failure(self: &Rc<Self>, root: &Path) {
        let again = count_button(button("Try again"), root);
        let message = &self.storage.message;
        message.append(&note(&tr("This drive could not be counted.")));
        message.append(&again);
    }

    fn show_clean_up_offer(self: &Rc<Self>, root: &Path, is_counted: bool) {
        let title = match drive_summary::clean_up() {
            Some(found) => {
                rust_i18n::t!("%{size} can be freed", size = i18n::file_size(found.bytes))
                    .into_owned()
            }
            None => tr("This drive is almost full"),
        };
        let review = primary("Review…");
        self.on_click(&review, |page| page.review_unused_files());
        let message = &self.storage.message;
        message.append(&label(&title, "overview-offer"));
        message.append(&note(&tr(
            "Caches, old downloads and project folders that can be built again. You choose what goes to the Trash.",
        )));
        message.append(&review);
        if !is_counted {
            message.append(&count_button(link("See what fills this drive"), root));
        }
    }

    fn show_first_offer(self: &Rc<Self>, root: &Path) {
        let count = count_button(primary("Count this drive"), root);
        let message = &self.storage.message;
        message.append(&label(&tr("See what fills this drive"), "overview-offer"));
        message.append(&note(&tr(
            "SFE adds up your folders and file types once, then shows them here. It only starts when you ask, and you can keep working.",
        )));
        message.append(&count);
        if drive_summary::counting().is_some() {
            message.append(&note(&tr("Another drive is being counted.")));
        }
    }

    fn show_rows(self: &Rc<Self>, root: &Path, count: &Count, baseline: Option<Baseline<'_>>) {
        let shows_kinds = drive_summary::shows_kinds();
        let rows = if shows_kinds {
            kind_rows(count)
        } else {
            folder_rows(root, count, baseline)
        };
        let detail = match baseline {
            _ if shows_kinds => tr("Files"),
            Some(baseline) if baseline.is_a_week_old && count.day >= today() - 1 => tr("This week"),
            Some(baseline) => {
                let date = day_name(baseline.count.day);
                rust_i18n::t!("Since %{date}", date = date).into_owned()
            }
            None => String::new(),
        };
        let columns = Columns::new();
        self.storage.rows.append(&columns.heading(&detail));
        let largest = rows.iter().map(|row| row.bytes).max().unwrap_or(0).max(1);
        for row in &rows {
            self.storage.rows.append(&self.row(row, largest, &columns));
        }
    }

    fn row(self: &Rc<Self>, row: &Row, largest: u64, columns: &Columns) -> gtk::Widget {
        let line = columns.line(row, row.bytes as f64 / largest as f64);
        let Some(folder) = row.folder.clone() else {
            line.add_css_class("overview-fill-row");
            return line.upcast();
        };
        let open = gtk::Button::builder().child(&line).has_frame(false).build();
        open.add_css_class("overview-fill-row");
        accessibility::set_label(
            &open,
            &format!("{}, {}", row.name, i18n::file_size(row.bytes)),
        );
        self.on_click(&open, move |page| page.open(Location::local(&folder)));
        open.upcast()
    }

    fn show_footer(self: &Rc<Self>, root: &Path, count: &Count, is_counting: bool) {
        let footer = &self.storage.footer;
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let when = modified_date_for_seconds(count.at, DateDisplay::Preferred);
        let counted = rust_i18n::t!("Last counted: %{date}", date = when);
        line.append(&label(&counted, "overview-note"));
        if !is_counting {
            line.append(&count_button(link("Count again"), root));
        }
        footer.append(&line);
        if count.unreadable > 0 {
            footer.append(&note(&tr("Folders you have no access to are left out.")));
        }
    }
}

/// Only one drive is counted at a time.
fn count_button(button: gtk::Button, root: &Path) -> gtk::Button {
    button.set_sensitive(drive_summary::counting().is_none());
    let root = root.to_path_buf();
    button.connect_clicked(move |_| drive_summary::count(root.clone()));
    button
}

fn show_space(space: &gtk::Box, mounted: &Mounted, drive: &SavedDrive) {
    let total = i18n::file_size(mounted.total);
    let is_nearly_full = mounted.is_nearly_full();
    let of_total = if is_nearly_full {
        rust_i18n::t!("free of %{total}, almost full", total = total)
    } else {
        rust_i18n::t!("free of %{total}", total = total)
    };
    let of_total_label = label(&of_total, "overview-note");
    let free = i18n::file_size(mounted.free);
    let used = bar(
        mounted.used_share(),
        &format!("{free} {of_total}"),
        "overview-used",
    );
    if is_nearly_full {
        of_total_label.add_css_class("nearly-full");
        if let Some(bar) = used.child() {
            bar.add_css_class("nearly-full");
        }
    }
    space.append(&label(&free, "overview-number"));
    space.append(&of_total_label);
    space.append(&used);
    append_line(space, drive.free_line(today(), mounted.free));
}

fn append_line(space: &gtk::Box, points: Vec<(Day, u64)>) {
    let (first, last) = (points[0], points[points.len() - 1]);
    if first == last {
        space.append(&note(&tr(
            "A line of your free space starts here tomorrow.",
        )));
        return;
    }
    let summary = since(first, last.1);
    let (captions, resting, by_point) = line_captions(&summary, &points);
    let shown = captions.clone();
    let line = free_line(points, &summary, move |point| {
        shown.set_visible_child(point.map_or(&resting, |index| &by_point[index]));
    });
    space.append(&line);
    space.append(&captions);
}

/// The summary and a text for each point, in the room of the largest one: the line above
/// must keep its width while the pointer moves over it.
fn line_captions(
    summary: &str,
    points: &[(Day, u64)],
) -> (gtk::Stack, gtk::Label, Vec<gtk::Label>) {
    let captions = gtk::Stack::new();
    let resting = note(summary);
    captions.add_child(&resting);
    let by_point: Vec<_> = points.iter().map(|point| note(&free_on(*point))).collect();
    for caption in &by_point {
        captions.add_child(caption);
    }
    (captions, resting, by_point)
}

fn free_on((day, free): (Day, u64)) -> String {
    let (size, date) = (i18n::file_size(free), day_name(day));
    rust_i18n::t!("%{size} free on %{date}", size = size, date = date).into_owned()
}

fn since((day, before): (Day, u64), free: u64) -> String {
    let date = day_name(day);
    match Growth::between(before, free) {
        Growth::Bigger(bytes) => {
            let size = i18n::file_size(bytes);
            rust_i18n::t!(
                "%{size} more free than on %{date}",
                size = size,
                date = date
            )
        }
        Growth::Smaller(bytes) => {
            let size = i18n::file_size(bytes);
            rust_i18n::t!(
                "%{size} less free than on %{date}",
                size = size,
                date = date
            )
        }
        Growth::Same | Growth::New => rust_i18n::t!("As much free as on %{date}", date = date),
    }
    .into_owned()
}

struct Row {
    name: String,
    bytes: u64,
    detail: String,
    folder: Option<PathBuf>,
    is_rest: bool,
}

impl Row {
    fn rest(bytes: u64, detail: String) -> Self {
        Self {
            name: tr("Everything else"),
            bytes,
            detail,
            folder: None,
            is_rest: true,
        }
    }
}

fn folder_rows(root: &Path, count: &Count, baseline: Option<Baseline<'_>>) -> Vec<Row> {
    let shown = &count.folders[..count.folders.len().min(ROWS_SHOWN)];
    let mut rows: Vec<_> = shown
        .iter()
        .filter_map(|folder| {
            let path = folder.path()?;
            let growth = baseline.and_then(|baseline| count.growth_since(baseline.count, folder));
            Some(Row {
                name: folder_name(root, &path),
                bytes: folder.bytes,
                detail: growth_text(growth),
                folder: Some(path),
                is_rest: false,
            })
        })
        .collect();
    let listed: u64 = shown.iter().map(|folder| folder.bytes).sum();
    let rest = count.bytes.saturating_sub(listed);
    let growth = baseline.map(|baseline| {
        let known = baseline.count.folders.iter();
        let before: u64 = known
            .filter(|known| shown.iter().any(|folder| folder.uri == known.uri))
            .map(|known| known.bytes)
            .sum();
        Growth::between(baseline.count.bytes.saturating_sub(before), rest)
    });
    if rest > 0 {
        rows.push(Row::rest(rest, growth_text(growth)));
    }
    rows
}

/// Folders in the home folder go by their names alone.
fn folder_name(root: &Path, folder: &Path) -> String {
    let home = gtk::glib::home_dir();
    let short = folder.strip_prefix(&home).or_else(|_| match root.to_str() {
        Some("/") => Ok(folder),
        _ => folder.strip_prefix(root),
    });
    short.unwrap_or(folder).display().to_string()
}

fn growth_text(growth: Option<Growth>) -> String {
    match growth {
        None => String::new(),
        Some(Growth::New) => tr("New"),
        Some(Growth::Same) => tr("No change"),
        Some(Growth::Bigger(bytes)) => format!("+{}", i18n::file_size(bytes)),
        Some(Growth::Smaller(bytes)) => format!("\u{2212}{}", i18n::file_size(bytes)),
    }
}

fn kind_rows(count: &Count) -> Vec<Row> {
    let shown: Vec<_> = count
        .kinds
        .iter()
        .filter_map(|used| Some((kind_name(used.kind)?, used)))
        .take(ROWS_SHOWN)
        .collect();
    let sum = |of: fn(&KindUse) -> u64| shown.iter().map(|(_, used)| of(used)).sum::<u64>();
    let rest_bytes = count.bytes.saturating_sub(sum(|used| used.bytes));
    let rest_files = count.files.saturating_sub(sum(|used| used.files));
    let mut rows: Vec<_> = shown
        .iter()
        .map(|(name, used)| Row {
            name: tr(name),
            bytes: used.bytes,
            detail: i18n::integer(used.files),
            folder: None,
            is_rest: false,
        })
        .collect();
    if rest_bytes > 0 {
        rows.push(Row::rest(rest_bytes, i18n::integer(rest_files)));
    }
    rows
}

fn kind_name(kind: FileKind) -> Option<&'static str> {
    Some(match kind {
        FileKind::Videos => "Videos",
        FileKind::Pictures => "Pictures",
        FileKind::Audio => "Audio",
        FileKind::Documents => "Documents",
        FileKind::Archives => "Archives",
        FileKind::Code => "Code",
        FileKind::Apps => "Apps and games",
        FileKind::Other => return None,
    })
}

/// Gives the columns of all rows the same widths.
struct Columns {
    names: gtk::SizeGroup,
    sizes: gtk::SizeGroup,
    details: gtk::SizeGroup,
}

impl Columns {
    fn new() -> Self {
        let group = || gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        Self {
            names: group(),
            sizes: group(),
            details: group(),
        }
    }

    fn heading(&self, detail: &str) -> gtk::Box {
        let filler = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        filler.set_hexpand(true);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.add_css_class("overview-fill-heading");
        let name = label("", "overview-note");
        self.names.add_widget(&name);
        line.append(&name);
        line.append(&filler);
        self.append_values(&line, &tr("Size"), detail);
        line
    }

    fn line(&self, row: &Row, share: f64) -> gtk::Box {
        let name = label(&row.name, "overview-fill-name");
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        name.set_width_chars(LEAST_NAME_CHARS);
        name.set_max_width_chars(NAME_CHARS);
        self.names.add_widget(&name);
        let class = if row.is_rest {
            "overview-rest"
        } else {
            "overview-fill"
        };
        let size = i18n::file_size(row.bytes);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.append(&name);
        line.append(&bar(share, &format!("{}, {size}", row.name), class));
        self.append_values(&line, &size, &row.detail);
        line
    }

    fn append_values(&self, line: &gtk::Box, size: &str, detail: &str) {
        for (text, class, group) in [
            (size, "overview-fill-size", &self.sizes),
            (detail, "overview-note", &self.details),
        ] {
            let value = label(text, class);
            value.add_css_class("numeric");
            value.set_ellipsize(gtk::pango::EllipsizeMode::None);
            value.set_xalign(1.0);
            group.add_widget(&value);
            line.append(&value);
        }
    }
}
