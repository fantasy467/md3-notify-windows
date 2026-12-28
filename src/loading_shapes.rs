//! Official Material 3 Expressive 7-shape loading indicator runtime.
//!
//! Shape geometry and cubic matching come from `soramanew/m3shapes` (Apache-2.0),
//! vendored by CirrusMusic (`third_party/m3shapes`). `m3shapes_data.rs` stores the
//! exact `Morph::match()` cubic pairs for the 7-shape sequence; this module runs the
//! CirrusMusic LoadingIndicator state machine: 650ms morph steps, a 200/0.6 spring
//! (+90deg per step), and a 4.666s/turn linear global rotation.
//!
//! Upstream licenses: soramanew/m3shapes (Apache-2.0); Guang233/CirrusMusic (MIT).

use crate::m3shapes_data::SHAPE_TRANSITIONS;
use crate::settings_ui;
use crate::spring::{Spring, SpringSpec};
use crate::toast_ui;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

const MORPH_STEP_SECONDS: f64 = 0.650;
const MORPH_ANGLE_STEP: f64 = 90.0;
const TURN_SECONDS: f64 = 4.666;
const TICK_MS: u64 = 16;
const MORPH_SPEC: SpringSpec = SpringSpec {
    stiffness: 200.0,
    damping_ratio: 0.6,
    spatial: false,
};
const MORPH_THRESHOLD: f64 = 0.01;

struct LoaderState {
    transition: usize,
    step_elapsed: f64,
    morph: Spring,
    morph_angle: f64,
    global_angle: f64,
    active: bool,
    animate: bool,
}

impl LoaderState {
    fn new() -> Self {
        Self {
            transition: 0,
            step_elapsed: 0.0,
            // Initial componentComplete state: sequence[1] (Cookie9Sided) shown at progress 1.
            morph: Spring::new(MORPH_SPEC, 1.0, MORPH_THRESHOLD),
            morph_angle: 0.0,
            global_angle: 0.0,
            active: false,
            animate: false,
        }
    }

    fn advance(&mut self, dt: f64) {
        self.step_elapsed += dt;
        while self.step_elapsed >= MORPH_STEP_SECONDS {
            self.step_elapsed -= MORPH_STEP_SECONDS;
            self.transition = (self.transition + 1) % SHAPE_TRANSITIONS.len();
            self.morph_angle = (self.morph_angle + MORPH_ANGLE_STEP) % 360.0;
            self.morph.snap_to(0.0);
            self.morph.set_target(1.0);
        }
        let _ = self.morph.tick(dt);
        self.global_angle = (self.global_angle + dt * 360.0 / TURN_SECONDS) % 360.0;
    }

    fn rotation_deg(&self) -> f64 {
        self.morph.value() * 90.0 + self.morph_angle + self.global_angle
    }

    fn path_commands(&self) -> String {
        build_shape_path(self.transition, self.morph.value(), self.rotation_deg())
    }
}

fn rotate_point(x: f32, y: f32, cos_a: f32, sin_a: f32) -> (f32, f32) {
    (x * cos_a - y * sin_a, x * sin_a + y * cos_a)
}

/// Interpolate the matched cubic pairs for `transition` at `progress` (clamped 0..1,
/// matching MorphShape.qml `morphProgress`) and rotate by `rotation_deg`.
pub fn build_shape_path(transition: usize, progress: f64, rotation_deg: f64) -> String {
    let Some(flat) = SHAPE_TRANSITIONS.get(transition) else {
        return String::new();
    };
    let p = progress.clamp(0.0, 1.0) as f32;
    let angle = (rotation_deg as f32) * PI as f32 / 180.0;
    let (sin_a, cos_a) = angle.sin_cos();
    let pairs = flat.len() / 16;
    let mut out = String::with_capacity(pairs * 64 + 16);
    for pair in 0..pairs {
        let base = pair * 16;
        // Generated layout: for each of the 8 coordinates, [start, end] interleaved.
        let mut pts = [0.0f32; 8];
        for j in 0..8 {
            let s = flat[base + j * 2];
            let e = flat[base + j * 2 + 1];
            pts[j] = s + (e - s) * p;
        }
        // Cubic point order: anchor0, control0, control1, anchor1.
        let mut r = [(0.0f32, 0.0f32); 4];
        for k in 0..4 {
            r[k] = rotate_point(pts[k * 2], pts[k * 2 + 1], cos_a, sin_a);
        }
        use std::fmt::Write;
        if pair == 0 {
            let _ = write!(out, "M {:.4} {:.4} ", r[0].0, r[0].1);
        }
        let _ = write!(
            out,
            "C {:.4} {:.4} {:.4} {:.4} {:.4} {:.4} ",
            r[1].0, r[1].1, r[2].0, r[2].1, r[3].0, r[3].1
        );
    }
    out.push('Z');
    out
}

struct Inner {
    loaders: Vec<LoaderState>,
    model: Rc<VecModel<SharedString>>,
    last_tick: Instant,
}

impl Inner {
    fn ensure_row(&mut self, id: usize) -> usize {
        while self.model.row_count() <= id {
            self.model.push(SharedString::from(""));
        }
        while self.loaders.len() <= id {
            self.loaders.push(LoaderState::new());
        }
        id
    }

    fn write_path(&mut self, id: usize) {
        let Some(loader) = self.loaders.get(id) else {
            return;
        };
        let commands = loader.path_commands();
        if self.model.row_count() > id {
            self.model.set_row_data(id, SharedString::from(commands));
        }
    }
}

struct LoaderHost {
    inner: RefCell<Inner>,
    timer: Timer,
    running: Cell<bool>,
}

impl LoaderHost {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            inner: RefCell::new(Inner {
                loaders: Vec::new(),
                model: Rc::new(VecModel::<SharedString>::default()),
                last_tick: Instant::now(),
            }),
            timer: Timer::default(),
            running: Cell::new(false),
        })
    }

    fn start(self: &Rc<Self>) {
        if self.running.replace(true) {
            return;
        }
        self.timer.stop();
        self.inner.borrow_mut().last_tick = Instant::now();
        let weak: Weak<LoaderHost> = Rc::downgrade(self);
        self.timer.start(
            TimerMode::Repeated,
            Duration::from_millis(TICK_MS),
            move || {
                if let Some(host) = weak.upgrade() {
                    host.tick();
                }
            },
        );
    }

    fn set_active(self: &Rc<Self>, id: i32, active: bool, animate: bool) {
        if id < 0 {
            return;
        }
        let id = id as usize;
        let any_animating;
        {
            let mut inner = self.inner.borrow_mut();
            inner.ensure_row(id);
            let became_active = active && !inner.loaders[id].active;
            inner.loaders[id].active = active;
            inner.loaders[id].animate = active && animate;
            if became_active {
                // Fresh animation starts from the canonical Cookie9Sided state; even with
                // animations disabled, the static official shape is rendered immediately.
                inner.loaders[id] = LoaderState {
                    active,
                    animate: active && animate,
                    ..LoaderState::new()
                };
                inner.write_path(id);
            }
            any_animating = inner.loaders.iter().any(|l| l.active && l.animate);
        }
        if any_animating {
            self.start();
        } else {
            self.running.set(false);
            self.timer.stop();
        }
    }

    fn tick(&self) {
        let now = Instant::now();
        let any_animating;
        {
            let mut inner = self.inner.borrow_mut();
            let dt = now
                .duration_since(inner.last_tick)
                .as_secs_f64()
                .clamp(0.001, 0.050);
            inner.last_tick = now;
            for id in 0..inner.loaders.len() {
                if !inner.loaders[id].active || !inner.loaders[id].animate {
                    continue;
                }
                inner.loaders[id].advance(dt);
                inner.write_path(id);
            }
            any_animating = inner.loaders.iter().any(|l| l.active && l.animate);
        }
        if !any_animating {
            self.running.set(false);
            self.timer.stop();
        }
    }
}

pub fn install_settings(window: &settings_ui::SettingsWindow) {
    let host = LoaderHost::new();
    let bus = window.global::<settings_ui::LoadingShapes>();
    bus.set_commands(ModelRc::from(host.inner.borrow().model.clone()));
    let h = Rc::clone(&host);
    bus.on_set_active(move |id, active, animate| h.set_active(id, active, animate));
}

pub fn install_toast(window: &toast_ui::ToastStackWindow) {
    let host = LoaderHost::new();
    let bus = window.global::<toast_ui::LoadingShapes>();
    bus.set_commands(ModelRc::from(host.inner.borrow().model.clone()));
    let h = Rc::clone(&host);
    bus.on_set_active(move |id, active, animate| h.set_active(id, active, animate));
}
