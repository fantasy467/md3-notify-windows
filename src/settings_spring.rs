//! Rust-side driver for the CirrusMusic three-spring switch runtime.
//!
//! One lightweight timer per settings window ticks at 8ms only while at least one
//! switch spring is active; once all springs settle the timer is stopped and the
//! event loop sleeps again (0% idle CPU).

use crate::settings_ui::{SettingsWindow, SpringBus};
use crate::spring::{DEFAULT_EFFECTS, FAST_SPATIAL, Spring};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

const TICK_MS: u64 = 8;
const SELECTION_THRESHOLD: f64 = 0.002;
const POSITION_THRESHOLD: f64 = 0.002;
const HANDLE_THRESHOLD: f64 = 0.05;

struct SwitchSprings {
    selection: Spring,
    position: Spring,
    handle: Spring,
}

impl SwitchSprings {
    fn new(selection_target: f32, position_target: f32, handle_target: f32, pressed: bool) -> Self {
        let _ = pressed;
        Self {
            selection: Spring::new(
                DEFAULT_EFFECTS,
                selection_target as f64,
                SELECTION_THRESHOLD,
            ),
            position: Spring::new(FAST_SPATIAL, position_target as f64, POSITION_THRESHOLD),
            handle: Spring::new(FAST_SPATIAL, handle_target as f64, HANDLE_THRESHOLD),
        }
    }

    fn any_active(&self) -> bool {
        self.selection.is_active() || self.position.is_active() || self.handle.is_active()
    }
}

struct Inner {
    switches: Vec<Option<SwitchSprings>>,
    selection_model: Rc<VecModel<f32>>,
    position_model: Rc<VecModel<f32>>,
    handle_model: Rc<VecModel<f32>>,
    last_tick: Instant,
}

impl Inner {
    fn ensure_row(&mut self, id: usize) {
        while self.switches.len() <= id {
            self.switches.push(None);
        }
        let required = id + 1;
        while self.selection_model.row_count() < required {
            self.selection_model.push(0.0);
            self.position_model.push(0.0);
            self.handle_model.push(14.0);
        }
    }

    fn write_values(&self, id: usize, s: &SwitchSprings) {
        self.selection_model
            .set_row_data(id, s.selection.value() as f32);
        self.position_model
            .set_row_data(id, s.position.value() as f32);
        self.handle_model.set_row_data(id, s.handle.value() as f32);
    }
}

struct SpringHost {
    inner: RefCell<Inner>,
    timer: Timer,
    running: Cell<bool>,
}

impl SpringHost {
    fn start_timer(self: &Rc<Self>) {
        if self.running.replace(true) {
            return;
        }
        self.timer.stop();
        self.inner.borrow_mut().last_tick = Instant::now();
        let weak: Weak<SpringHost> = Rc::downgrade(self);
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

    fn register(&self, id: i32, selection_target: f32, position_target: f32, handle_target: f32) {
        if id < 0 {
            return;
        }
        let id = id as usize;
        let mut inner = self.inner.borrow_mut();
        inner.ensure_row(id);
        let springs = SwitchSprings::new(selection_target, position_target, handle_target, false);
        inner.write_values(id, &springs);
        if inner.switches[id].is_none() {
            inner.switches[id] = Some(springs);
        }
    }

    fn retarget(
        self: &Rc<Self>,
        id: i32,
        selection_target: f32,
        position_target: f32,
        handle_target: f32,
    ) {
        if id < 0 {
            return;
        }
        let id = id as usize;
        let any_active;
        {
            let mut inner = self.inner.borrow_mut();
            inner.ensure_row(id);
            if inner.switches[id].is_none() {
                let springs =
                    SwitchSprings::new(selection_target, position_target, handle_target, false);
                inner.write_values(id, &springs);
                inner.switches[id] = Some(springs);
            }
            let Some(springs) = inner.switches[id].as_mut() else {
                return;
            };
            let s_t = selection_target as f64;
            let p_t = position_target as f64;
            let h_t = handle_target as f64;
            if (springs.selection.target() - s_t).abs() > 1e-6 {
                springs.selection.set_target(s_t);
            }
            if (springs.position.target() - p_t).abs() > 1e-6 {
                springs.position.set_target(p_t);
            }
            if (springs.handle.target() - h_t).abs() > 1e-6 {
                springs.handle.set_target(h_t);
            }
            any_active = springs.any_active();
        }
        if any_active {
            self.start_timer();
        }
    }

    fn tick(&self) {
        let now = Instant::now();
        let mut updates: Vec<(usize, f32, f32, f32)> = Vec::new();
        let mut any_active = false;
        {
            let mut inner = self.inner.borrow_mut();
            let dt = now
                .duration_since(inner.last_tick)
                .as_secs_f64()
                .clamp(0.001, 0.033);
            inner.last_tick = now;
            for id in 0..inner.switches.len() {
                let Some(springs) = inner.switches[id].as_mut() else {
                    continue;
                };
                if !springs.any_active() {
                    continue;
                }
                let mut changed = false;
                if springs.selection.is_active() && springs.selection.tick(dt) {
                    changed = true;
                }
                if springs.position.is_active() && springs.position.tick(dt) {
                    changed = true;
                }
                if springs.handle.is_active() && springs.handle.tick(dt) {
                    changed = true;
                }
                if changed {
                    updates.push((
                        id,
                        springs.selection.value() as f32,
                        springs.position.value() as f32,
                        springs.handle.value() as f32,
                    ));
                }
                if springs.any_active() {
                    any_active = true;
                }
            }
            for (id, s_val, p_val, h_val) in updates {
                inner.selection_model.set_row_data(id, s_val);
                inner.position_model.set_row_data(id, p_val);
                inner.handle_model.set_row_data(id, h_val);
            }
        }
        if !any_active {
            self.running.set(false);
            self.timer.stop();
        }
    }
}

/// Install the global `SpringBus` callbacks for a freshly created settings window.
pub fn install(window: &SettingsWindow) {
    let selection_model = Rc::new(VecModel::<f32>::default());
    let position_model = Rc::new(VecModel::<f32>::default());
    let handle_model = Rc::new(VecModel::<f32>::default());
    let bus = window.global::<SpringBus>();
    bus.set_selection(ModelRc::from(selection_model.clone()));
    bus.set_position(ModelRc::from(position_model.clone()));
    bus.set_handle(ModelRc::from(handle_model.clone()));

    let host = Rc::new(SpringHost {
        inner: RefCell::new(Inner {
            switches: Vec::new(),
            selection_model,
            position_model,
            handle_model,
            last_tick: Instant::now(),
        }),
        timer: Timer::default(),
        running: Cell::new(false),
    });

    {
        let host = Rc::clone(&host);
        bus.on_register(move |id, s, p, h| host.register(id, s, p, h));
    }
    {
        let host = Rc::clone(&host);
        bus.on_set_target(move |id, s, p, h| host.retarget(id, s, p, h));
    }
}
