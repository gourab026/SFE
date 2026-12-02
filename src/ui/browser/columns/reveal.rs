// SPDX-License-Identifier: MIT

use super::*;

#[derive(Clone, Copy, Debug)]
pub(in crate::ui::browser) struct ColumnSpan {
    pub left: f64,
    pub right: f64,
    pub trailing: f64,
}

impl ColumnSpan {
    pub fn width(self) -> f64 {
        self.right - self.left
    }

    pub fn reveal_target(self, current: f64, page_size: f64, lower: f64, upper: f64) -> f64 {
        let maximum = (upper - page_size).max(lower);
        // A column wider than the viewport is as visible as it gets while it fills it.
        let visible = if self.width() > page_size {
            self.left <= current && current + page_size <= self.right
        } else {
            self.left >= current && self.right <= current + page_size
        };
        if visible {
            return current.clamp(lower, maximum);
        }
        (self.right + self.trailing - page_size)
            .min(self.left)
            .clamp(lower, maximum)
    }
}

impl ViewState {
    pub(super) fn reveal_column_only(self: &Rc<Self>, depth: usize, location: &Location) {
        if self.browser.location_at(depth).as_ref() != Some(location) {
            return;
        }
        self.browser.set_active_column(depth);
        self.browser.focus_active();
        let shell = self
            .columns
            .borrow()
            .get(depth)
            .map(|column| column.shell.clone());
        if let Some(shell) = shell {
            self.reveal_column(shell);
        }
    }

    fn reveal_column_at(self: &Rc<Self>, depth: usize) {
        let shell = self
            .columns
            .borrow()
            .get(depth)
            .map(|column| column.shell.clone());
        if let Some(shell) = shell {
            self.reveal_column(shell);
        }
    }

    fn clipped_column(&self, x: f64, y: f64) -> Option<(usize, Location)> {
        let page = self.scroller.width() as f32;
        self.columns
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(depth, column)| {
                let bounds = column.shell.compute_bounds(&self.scroller)?;
                let partial = bounds.width() <= page + 1.0
                    && (bounds.x() < -1.0 || bounds.x() + bounds.width() > page + 1.0);
                (partial && bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)))
                    .then(|| Some((depth, self.browser.location_at(depth)?)))
                    .flatten()
            })
    }

    pub(in crate::ui::browser) fn install_column_peek_targets(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        crate::ui::frame::after_layout(&self.scroller, move |scroller| {
            let Some(state) = weak.upgrade() else {
                return;
            };
            let page = scroller.width() as f32;
            for column in state.columns.borrow().iter() {
                let Some(bounds) = column.shell.compute_bounds(scroller) else {
                    continue;
                };
                let visible =
                    ((bounds.x() + bounds.width()).min(page) - bounds.x().max(0.0)).max(0.0);
                let partial =
                    bounds.width() <= page + 1.0 && visible > 1.0 && visible < bounds.width() - 1.0;
                column.reveal_button.set_visible(partial);
                if partial {
                    column.reveal_button.set_halign(if bounds.x() < 0.0 {
                        gtk::Align::End
                    } else {
                        gtk::Align::Start
                    });
                    column
                        .reveal_button
                        .set_width_request(visible.floor() as i32);
                }
            }
        });
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pending = Rc::new(RefCell::new(None));
        let peek_sequence = Rc::new(Cell::new(false));
        let origin = Rc::new(Cell::new(None::<(f64, f64)>));
        let origin_for_press = origin.clone();
        let origin_for_release = origin.clone();
        let weak = Rc::downgrade(self);
        let pressed = pending.clone();
        let sequence = peek_sequence.clone();
        click.connect_pressed(move |gesture, count, x, y| {
            if count > 1 && sequence.get() {
                origin_for_press.set(None);
                gesture.set_state(gtk::EventSequenceState::Claimed);
                return;
            }
            origin_for_press.set(Some((x, y)));
            let target = weak.upgrade().and_then(|state| {
                // A clipped column's resize edge still resizes it.
                if resize_edge(&state, x, y).is_some() {
                    return None;
                }
                let (depth, location) = state.clipped_column(x, y)?;
                let surface = gesture.widget()?;
                let picked = surface.pick(x, y, gtk::PickFlags::DEFAULT)?;
                Some((depth, location, is_file_row_target(picked)))
            });
            // A row keeps its own click and the column scrolls into view after it.
            let claims = target.as_ref().is_some_and(|(_, _, row)| !row);
            sequence.set(claims);
            *pressed.borrow_mut() = target;
            if claims {
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        let weak = Rc::downgrade(self);
        let released = pending.clone();
        click.connect_released(move |gesture, count, x, y| {
            let (Some((start_x, start_y)), Some(surface)) =
                (origin_for_release.take(), gesture.widget())
            else {
                released.borrow_mut().take();
                return;
            };
            let target = released.borrow_mut().take();
            if surface.drag_check_threshold(start_x as i32, start_y as i32, x as i32, y as i32) {
                return;
            }
            let Some((depth, location, row)) = target.filter(|_| count == 1) else {
                return;
            };
            if row {
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(state) = weak.upgrade() {
                        state.reveal_column_at(depth);
                    }
                });
            } else if let Some(state) = weak.upgrade() {
                state.reveal_column_only(depth, &location);
            }
        });
        let origin_for_stop = origin;
        click.connect_stopped(move |_| {
            origin_for_stop.set(None);
            pending.borrow_mut().take();
        });
        self.scroller.add_controller(click);
    }
}
