// SPDX-License-Identifier: MIT

//! A small panel from which everything in the window can be reached by typing.

mod files;
mod menu_rows;
mod model;
mod panel;

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::SearchItem,
    ui::{
        accessibility,
        keys::{
            self, KeyPress,
            bindings::{
                BACKSPACE, DOWN, ENTER_ANY_SHIFT, ESCAPE_ANY, LEFT, QUICK_MENU, RIGHT, SEARCH, UP,
            },
        },
    },
};
use files::FileNames;
pub(in crate::ui) use menu_rows::{MenuRow, runnable_rows};
pub(in crate::ui) use model::{
    Level, Row, RowIcon, RowRun, Section, Sections, flat_from_menu, from_menu,
};
use model::{RESULTS_PER_KIND, matching};
use panel::{Widgets, row_widget, spoken};

/// What the menu lists, as read when it opened.
pub(in crate::ui) struct Contents {
    /// The short groups shown before anything is typed.
    pub first: Sections,
    /// Everything that typing searches, with one section for each kind.
    pub all: Sections,
}

type Reread = Rc<dyn Fn()>;

/// The window around the menu.
pub(in crate::ui) struct Host {
    /// Reads the contents before the field takes the focus from the files. The
    /// given closure asks for the rows to be read again.
    pub read: Box<dyn Fn(&Reread) -> Contents>,
    pub open_file: Rc<dyn Fn(SearchItem)>,
    /// Hands the typed text to the search for files.
    pub search_files: Rc<dyn Fn(String)>,
    pub dismissed: Box<dyn Fn()>,
}

/// One opened level, and the text and row it was opened from.
struct Opened {
    level: Level,
    typed_before: String,
    opened_from: Option<RowName>,
}

/// Names a row across a new reading of the rows.
type RowName = (String, String);

struct State {
    widgets: Widgets,
    host: Host,
    contents: RefCell<Option<Contents>>,
    /// `Contents::all` as last read; typing alone does not read it again.
    searchable: RefCell<Option<Vec<Section>>>,
    levels: RefCell<Vec<Opened>>,
    rows: RefCell<Vec<Row>>,
    files: Rc<FileNames>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
    change_queued: Cell<bool>,
    /// Set while the field changes together with the level.
    replacing_text: Cell<bool>,
    /// Cleared when a row runs, so the focus goes to the files.
    focus_restore: Rc<Cell<bool>>,
}

#[derive(Clone)]
pub(in crate::ui) struct QuickMenu {
    state: Rc<State>,
}

impl QuickMenu {
    pub(in crate::ui) fn new(host: Host) -> Self {
        let widgets = Widgets::build();
        let focus_restore =
            super::modal::remember_persistent_modal_focus(widgets.layer.upcast_ref());
        let state = Rc::new(State {
            widgets,
            host,
            contents: RefCell::default(),
            searchable: RefCell::default(),
            levels: RefCell::default(),
            rows: RefCell::default(),
            files: Rc::default(),
            changed: RefCell::default(),
            change_queued: Cell::new(false),
            replacing_text: Cell::new(false),
            focus_restore,
        });
        let weak = Rc::downgrade(&state);
        state
            .changed
            .replace(Some(Rc::new(move || queue_change(&weak))));
        connect(&state);
        install_backdrop_click(&state);
        follow_values(&state);
        Self { state }
    }

    pub(in crate::ui) fn widget(&self) -> gtk::Widget {
        self.state.widgets.layer.clone().upcast()
    }

    pub(in crate::ui) fn is_visible(&self) -> bool {
        self.state.widgets.layer.is_visible()
    }

    pub(in crate::ui) fn show(&self) {
        let state = &self.state;
        if self.is_visible() {
            return;
        }
        let contents = (state.host.read)(&state.changed());
        state.contents.replace(Some(contents));
        state.levels.borrow_mut().clear();
        state.searchable.take();
        state.widgets.layer.set_visible(true);
        super::browser::animate_in(&state.widgets.layer);
        set_text(state, "");
        render(state, Select::First);
        state.widgets.field.grab_focus_without_selecting();
    }

    pub(in crate::ui) fn hide(&self) {
        close(&self.state, || {});
    }
}

impl State {
    fn changed(&self) -> Rc<dyn Fn()> {
        self.changed.borrow().clone().expect("installed on build")
    }

    fn query(&self) -> String {
        self.widgets.field.text().trim().to_owned()
    }

    fn at_first_level(&self) -> bool {
        self.levels.borrow().is_empty()
    }

    fn selected(&self) -> Option<Row> {
        let index = self.widgets.list.selected_row()?.index();
        self.rows
            .borrow()
            .get(usize::try_from(index).ok()?)
            .cloned()
    }
}

/// Which row a new list starts on.
enum Select {
    First,
    /// The current value of a choice, or the first row.
    Ticked,
    Named(Option<RowName>),
}

fn connect(state: &Rc<State>) {
    let widgets = &state.widgets;
    let weak = Rc::downgrade(state);
    widgets.field.connect_changed(move |_| {
        if let Some(state) = weak.upgrade()
            && !state.replacing_text.get()
        {
            render(&state, Select::First);
        }
    });
    // Enter reaches the field only after an input method commits and passes it back.
    let weak = Rc::downgrade(state);
    widgets.field.connect_activate(move |_| {
        if let Some(state) = weak.upgrade() {
            run_selected(&state);
        }
    });
    let weak = Rc::downgrade(state);
    widgets.list.connect_row_activated(move |list, row| {
        if let Some(state) = weak.upgrade() {
            list.select_row(Some(row));
            run_selected(&state);
        }
    });
    let weak = Rc::downgrade(state);
    widgets.list.connect_row_selected(move |_, _| {
        if let Some(state) = weak.upgrade() {
            describe_selected(&state);
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(state);
    keys::on_press(&keys, move |_, press| {
        weak.upgrade().map_or(glib::Propagation::Proceed, |state| {
            handle_key(&state, press)
        })
    });
    widgets.layer.add_controller(keys);
}

/// The field keeps the focus, so it also says which row Enter would run.
fn describe_selected(state: &State) {
    let selected = state.selected();
    state
        .widgets
        .hints
        .show(selected.as_ref(), !state.at_first_level());
    let description = selected.as_ref().map(spoken);
    accessibility::set_description(&state.widgets.field, description.as_deref());
}

fn handle_key(state: &Rc<State>, press: &KeyPress) -> glib::Propagation {
    let press = &press.untyped();
    let field = &state.widgets.field;
    if press.is(ESCAPE_ANY) || press.is(QUICK_MENU) {
        close(state, || {});
    } else if press.is_any(&[DOWN, UP]) {
        move_selection(state, if press.is(DOWN) { 1 } else { -1 });
    } else if press.is(ENTER_ANY_SHIFT) {
        run_selected(state);
    } else if press.is(RIGHT) && caret_is_at_end(field) {
        let Some(Row {
            run: RowRun::Open(level),
            ..
        }) = state.selected()
        else {
            return glib::Propagation::Proceed;
        };
        open(state, level);
    } else if (press.is(LEFT) && caret_is_at_start(field))
        || (press.is(BACKSPACE) && field.text().is_empty())
    {
        if !go_back(state) {
            return glib::Propagation::Proceed;
        }
    } else {
        return glib::Propagation::Proceed;
    }
    glib::Propagation::Stop
}

fn caret_is_at_start(field: &gtk::Entry) -> bool {
    field.position() == 0 && field.selection_bounds().is_none()
}

fn caret_is_at_end(field: &gtk::Entry) -> bool {
    field.position() == i32::from(field.text_length()) && field.selection_bounds().is_none()
}

fn move_selection(state: &State, direction: i32) {
    let widgets = &state.widgets;
    if !widgets
        .field
        .delegate()
        .is_some_and(|text| text.has_focus())
    {
        widgets.field.grab_focus_without_selecting();
    }
    let last = state.rows.borrow().len() as i32 - 1;
    if last < 0 {
        return;
    }
    let next = widgets
        .list
        .selected_row()
        .map_or(0, |row| (row.index() + direction).clamp(0, last));
    select(state, next);
}

fn select(state: &State, index: i32) {
    let widgets = &state.widgets;
    let Some(row) = widgets.list.row_at_index(index) else {
        return;
    };
    widgets.list.select_row(Some(&row));
    if index == 0 {
        // Shows the heading above the first row as well.
        widgets.scroller.vadjustment().set_value(0.0);
    } else if let Some(bounds) = row.compute_bounds(&widgets.list) {
        let top = f64::from(bounds.y());
        widgets
            .scroller
            .vadjustment()
            .clamp_page(top, top + f64::from(bounds.height()));
    }
}

fn run_selected(state: &Rc<State>) {
    let Some(row) = state.selected() else {
        return;
    };
    match row.run {
        RowRun::Command(run) => {
            state.focus_restore.set(false);
            close(state, move || run());
        }
        RowRun::Change(run) => {
            run();
            (state.changed())();
        }
        RowRun::Open(level) => open(state, level),
    }
}

fn open(state: &Rc<State>, level: Level) {
    let opened = Opened {
        level,
        typed_before: state.widgets.field.text().into(),
        opened_from: state.selected().as_ref().map(row_name),
    };
    state.levels.borrow_mut().push(opened);
    set_text(state, "");
    render(state, Select::Ticked);
    state.widgets.field.grab_focus_without_selecting();
}

/// Returns whether there was a level to leave.
fn go_back(state: &Rc<State>) -> bool {
    let Some(left) = state.levels.borrow_mut().pop() else {
        return false;
    };
    set_text(state, &left.typed_before);
    render(state, Select::Named(left.opened_from));
    true
}

fn set_text(state: &State, text: &str) {
    state.replacing_text.set(true);
    state.widgets.field.set_text(text);
    state.widgets.field.set_position(-1);
    state.replacing_text.set(false);
}

fn queue_change(state: &Weak<State>) {
    let Some(strong) = state.upgrade() else {
        return;
    };
    if !strong.widgets.layer.is_visible() || strong.change_queued.replace(true) {
        return;
    }
    let state = state.clone();
    glib::idle_add_local_once(move || {
        let Some(state) = state.upgrade() else {
            return;
        };
        state.change_queued.set(false);
        if !is_open(&state) {
            return;
        }
        state.searchable.take();
        let selected = state.selected().as_ref().map(row_name);
        render(&state, Select::Named(selected));
        // A new view or theme can take the focus with the widgets it replaces.
        let field = &state.widgets.field;
        if !field.delegate().is_some_and(|text| text.has_focus()) {
            field.grab_focus_without_selecting();
        }
    });
}

fn is_open(state: &State) -> bool {
    state.widgets.layer.is_visible() && !state.widgets.layer.has_css_class("dismissing")
}

/// Values shown in the panel follow changes from anywhere, such as another window.
fn follow_values(state: &Rc<State>) {
    let layer = &state.widgets.layer;
    let (preferences, themes) = (state.changed(), state.changed());
    super::preferences::PreferenceManager::shared().bind_preference(
        layer,
        |_| super::settings::quick_values(),
        move |_, _| preferences(),
    );
    super::theme::ThemeManager::shared().bind_theme_preference(
        layer,
        |_| super::settings::quick_values(),
        move |_, _| themes(),
    );
}

fn render(state: &Rc<State>, select_row: Select) {
    let query = state.query();
    let at_first_level = state.at_first_level();
    let names = if at_first_level { query.as_str() } else { "" };
    state.files.ask(names, &state.changed());
    let sections = sections(state, &query);
    show_path(state);
    let nothing_found = !query.is_empty()
        && sections.is_empty()
        && (!at_first_level || state.files.found(&query).is_some());
    state.widgets.status.set_visible(nothing_found);

    let icons = if at_first_level {
        true
    } else {
        state
            .levels
            .borrow()
            .last()
            .is_some_and(|opened| opened.level.icons)
    };
    let offers_search = !query.is_empty() && (at_first_level || sections.is_empty());
    let more = offers_search.then(|| Section::untitled(vec![search_row(state, &query)]));
    fill(state, sections.into_iter().chain(more), (&query, icons));
    let rows = state.rows.borrow();
    let index = match select_row {
        Select::First => None,
        Select::Ticked => rows.iter().position(|row| row.ticked == Some(true)),
        Select::Named(name) => rows.iter().position(|row| Some(row_name(row)) == name),
    };
    drop(rows);
    select(state, index.unwrap_or(0) as i32);
    describe_selected(state);
}

fn row_name(row: &Row) -> RowName {
    (row.label.clone(), row.detail.clone())
}

/// Everything found for `query`, or the plain list when nothing is typed.
fn sections(state: &State, query: &str) -> Vec<Section> {
    let levels = state.levels.borrow();
    if let Some(opened) = levels.last() {
        let sections = (opened.level.sections)();
        return if query.is_empty() {
            sections
        } else {
            matching(sections, query, usize::MAX)
        };
    }
    let contents = state.contents.borrow();
    let Some(contents) = contents.as_ref() else {
        return Vec::new();
    };
    if query.is_empty() {
        return (contents.first)();
    }
    let mut searchable = state.searchable.borrow_mut();
    let all = searchable.get_or_insert_with(|| (contents.all)());
    let mut found = matching(all.iter().cloned(), query, RESULTS_PER_KIND);
    let files: Vec<_> = state
        .files
        .found(query)
        .unwrap_or_default()
        .into_iter()
        .map(|item| file_row(&state.host.open_file, item))
        .collect();
    if !files.is_empty() {
        found.push(Section::new(tr("Files"), files));
    }
    found
}

fn file_row(open_file: &Rc<dyn Fn(SearchItem)>, item: SearchItem) -> Row {
    let icon = if item.is_directory {
        icons::FOLDER
    } else {
        super::browser::icon_for_name(&item.name)
    };
    let folder = item
        .path
        .parent()
        .map(|folder| super::browser::compact_display_path(&Location::local(folder)))
        .unwrap_or_default();
    let open_file = open_file.clone();
    Row::command(item.name.clone(), move || open_file(item.clone()))
        .icon(RowIcon::Named(icon))
        .detail(folder)
}

/// The last row while something is typed: the whole search with the same text.
fn search_row(state: &State, query: &str) -> Row {
    let (search, text) = (state.host.search_files.clone(), query.to_owned());
    Row::command(
        rust_i18n::t!("Search all files for “%{query}”", query = query),
        move || search(text.clone()),
    )
    .icon(RowIcon::Named(icons::SEARCH))
    .keys(keys::label(&keys::Keys::One(SEARCH.shown())))
}

fn fill(state: &State, sections: impl Iterator<Item = Section>, (query, icons): (&str, bool)) {
    let widgets = &state.widgets;
    let mut rows = Vec::new();
    let mut headings = Vec::new();
    for section in sections {
        let mut heading = section.heading;
        for row in section.rows {
            headings.push(heading.take());
            rows.push(row);
        }
    }
    widgets.list.unselect_all();
    widgets.list.remove_all();
    widgets.headings.replace(headings);
    for row in &rows {
        widgets.list.append(&row_widget(row, query, icons));
    }
    state.rows.replace(rows);
    widgets.list.invalidate_headers();
}

/// The field says which level is open and what typing does there.
fn show_path(state: &State) {
    let levels = state.levels.borrow();
    let titles: Vec<_> = levels
        .iter()
        .map(|opened| opened.level.title.as_str())
        .collect();
    let path = titles.join(" / ");
    let prompt = levels.last().map_or_else(
        || tr("Go somewhere or do something"),
        |opened| opened.level.prompt.clone(),
    );
    let widgets = &state.widgets;
    widgets.path.set_visible(!path.is_empty());
    widgets.path.set_text(&format!("{path} /"));
    widgets.field.set_placeholder_text(Some(&prompt));
    let name = if path.is_empty() {
        prompt
    } else {
        format!("{path}: {prompt}")
    };
    accessibility::set_label(&widgets.field, &name);
}

/// Hides the panel and then runs `after`, which may open a dialog in its place.
fn close(state: &Rc<State>, after: impl FnOnce() + 'static) {
    let layer = &state.widgets.layer;
    if !is_open(state) {
        return;
    }
    state.files.stop();
    layer.add_css_class("dismissing");
    layer.set_sensitive(false);
    let state = state.clone();
    super::browser::animate_out(layer, move || {
        let layer = &state.widgets.layer;
        layer.set_visible(false);
        layer.remove_css_class("dismissing");
        layer.set_sensitive(true);
        let contents = state.contents.take();
        (state.host.dismissed)();
        after();
        // Menu commands run in an idle of their own, which still needs their menu.
        glib::idle_add_local_once(move || drop(contents));
        state.levels.borrow_mut().clear();
        state.searchable.take();
        state.rows.borrow_mut().clear();
        state.widgets.list.remove_all();
    });
}

#[expect(
    deprecated,
    reason = "GTK 4.12 deprecated translate_coordinates and allocation without a replacement for click-in-bounds checks"
)]
fn install_backdrop_click(state: &Rc<State>) {
    let weak = Rc::downgrade(state);
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |_, _, x, y| {
        let Some(state) = weak.upgrade() else {
            return;
        };
        let (layer, panel) = (&state.widgets.layer, &state.widgets.panel);
        let on_panel = panel
            .translate_coordinates(layer, 0.0, 0.0)
            .is_some_and(|(left, top)| {
                let size = panel.allocation();
                (left..left + f64::from(size.width())).contains(&x)
                    && (top..top + f64::from(size.height())).contains(&y)
            });
        if !on_panel {
            close(&state, || {});
        }
    });
    state.widgets.layer.add_controller(click);
}

#[cfg(test)]
mod tests;
