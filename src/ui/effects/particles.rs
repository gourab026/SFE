// SPDX-License-Identifier: MIT

//! Soft dots drifting up behind the sidebar. One tick callback drives them at
//! about 30 frames a second, and only while the window is active and motion
//! is not reduced; otherwise nothing runs.

use std::{
    cell::{Cell, RefCell},
    f64::consts::TAU,
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

const COUNT: usize = 28;
const FRAME_MICROS: i64 = 33_000;
/// The longest step one frame may take, so a pause never makes dots jump.
const MAX_STEP_SECONDS: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Particle {
    /// Across and up the layer, as fractions of its width and height.
    pub(super) x: f64,
    pub(super) y: f64,
    /// Heights per second.
    speed: f64,
    phase: f64,
    sway: f64,
    radius: f64,
    alpha: f64,
}

/// The particles and the small generator that places them.
pub(super) struct Field {
    pub(super) particles: Vec<Particle>,
    seed: u64,
}

impl Field {
    pub(super) fn new(seed: u64) -> Self {
        let mut field = Self {
            particles: Vec::with_capacity(COUNT),
            seed: seed | 1,
        };
        for _ in 0..COUNT {
            let y = field.next();
            let particle = field.particle(y);
            field.particles.push(particle);
        }
        field
    }

    /// xorshift64: enough for placing dots.
    fn next(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn particle(&mut self, y: f64) -> Particle {
        Particle {
            x: self.next(),
            y,
            speed: 0.012 + self.next() * 0.02,
            phase: self.next() * TAU,
            sway: 3.0 + self.next() * 6.0,
            radius: 0.8 + self.next() * 1.1,
            alpha: 0.12 + self.next() * 0.25,
        }
    }

    /// Moves every dot up; one that leaves the top comes back at the bottom.
    pub(super) fn advance(&mut self, seconds: f64) {
        let seconds = seconds.clamp(0.0, MAX_STEP_SECONDS);
        for index in 0..self.particles.len() {
            let particle = &mut self.particles[index];
            particle.y -= particle.speed * seconds;
            particle.phase = (particle.phase + seconds * 0.6) % TAU;
            if particle.y < -0.03 {
                self.particles[index] = self.particle(1.03);
            }
        }
    }

    fn draw(&self, cairo: &gtk::cairo::Context, width: f64, height: f64, color: gtk::gdk::RGBA) {
        for particle in &self.particles {
            let x = particle.x * width + particle.sway * particle.phase.sin();
            let y = particle.y * height;
            cairo.set_source_rgba(
                f64::from(color.red()),
                f64::from(color.green()),
                f64::from(color.blue()),
                particle.alpha,
            );
            cairo.arc(x, y, particle.radius, 0.0, TAU);
            let _ = cairo.fill();
        }
    }
}

pub(in crate::ui) struct Layer {
    area: glib::WeakRef<gtk::DrawingArea>,
    host: glib::WeakRef<gtk::Widget>,
    field: RefCell<Field>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    last_frame: Cell<Option<i64>>,
    watched_window: RefCell<Option<glib::WeakRef<gtk::Window>>>,
}

impl Layer {
    /// The layer and its drawing area; the caller keeps the area, the layer
    /// only a weak reference to it.
    pub(super) fn new(host: &gtk::Widget) -> (Rc<Self>, gtk::DrawingArea) {
        let area = gtk::DrawingArea::new();
        area.add_css_class("sidebar-particles");
        area.set_can_target(false);
        area.set_can_focus(false);
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_accessible_role(gtk::AccessibleRole::Presentation);
        let layer = Rc::new(Self {
            area: area.downgrade(),
            host: host.downgrade(),
            field: RefCell::new(Field::new(glib::monotonic_time().unsigned_abs())),
            tick: RefCell::new(None),
            last_frame: Cell::new(None),
            watched_window: RefCell::new(None),
        });
        let weak = Rc::downgrade(&layer);
        area.set_draw_func(move |area, cairo, width, height| {
            if let Some(layer) = weak.upgrade() {
                let field = layer.field.borrow();
                field.draw(cairo, f64::from(width), f64::from(height), area.color());
            }
        });
        let weak = Rc::downgrade(&layer);
        area.connect_map(move |_| sync_weak(&weak));
        let weak = Rc::downgrade(&layer);
        area.connect_unmap(move |_| sync_weak(&weak));
        watch_toolkit_animations();
        (layer, area)
    }

    pub(super) fn is_alive(&self) -> bool {
        self.area.upgrade().is_some()
    }

    /// Shows the layer while particles are on, and runs it only while it is
    /// on screen in the active window with motion allowed.
    pub(super) fn sync(self: &Rc<Self>) {
        let Some(area) = self.area.upgrade() else {
            return;
        };
        let on = super::particles_on();
        area.set_visible(on);
        if let Some(host) = self.host.upgrade() {
            if on {
                host.add_css_class(super::PARTICLES_CLASS);
            } else {
                host.remove_css_class(super::PARTICLES_CLASS);
            }
        }
        let window = self.watch_window(&area);
        let run = on
            && area.is_mapped()
            && window.is_some_and(|window| window.is_active())
            && crate::ui::motion::animations_enabled();
        let running = self.tick.borrow().is_some();
        if run && !running {
            self.start(&area);
        } else if !run && let Some(tick) = self.tick.take() {
            tick.remove();
        }
    }

    fn start(self: &Rc<Self>, area: &gtk::DrawingArea) {
        self.last_frame.set(None);
        let weak = Rc::downgrade(self);
        let tick = area.add_tick_callback(move |area, clock| {
            let Some(layer) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let frame = clock.frame_time();
            let last = layer.last_frame.get();
            if last.is_some_and(|last| frame - last < FRAME_MICROS) {
                return glib::ControlFlow::Continue;
            }
            layer.last_frame.set(Some(frame));
            let seconds = last.map_or(0.0, |last| (frame - last) as f64 / 1_000_000.0);
            layer.field.borrow_mut().advance(seconds);
            area.queue_draw();
            glib::ControlFlow::Continue
        });
        self.tick.replace(Some(tick));
    }

    /// The layer's window, followed so the dots stop when it loses focus.
    fn watch_window(self: &Rc<Self>, area: &gtk::DrawingArea) -> Option<gtk::Window> {
        let window = area.root().and_downcast::<gtk::Window>()?;
        let watched = self
            .watched_window
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade);
        if watched.as_ref() != Some(&window) {
            let weak = Rc::downgrade(self);
            window.connect_is_active_notify(move |_| sync_weak(&weak));
            self.watched_window.replace(Some(window.downgrade()));
        }
        Some(window)
    }
}

fn sync_weak(layer: &Weak<Layer>) {
    if let Some(layer) = layer.upgrade() {
        layer.sync();
    }
}

thread_local! {
    static WATCHING_TOOLKIT: Cell<bool> = const { Cell::new(false) };
}

/// Follows the desktop's own animation setting once per process.
fn watch_toolkit_animations() {
    if WATCHING_TOOLKIT.replace(true) {
        return;
    }
    if let Some(settings) = gtk::Settings::default() {
        settings.connect_gtk_enable_animations_notify(|_| super::sync_layers());
    }
}
