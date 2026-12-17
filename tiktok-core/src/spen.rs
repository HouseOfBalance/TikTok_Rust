#![allow(non_snake_case)]
use crate::{jni::*, preferences::*};
use std::sync::{Mutex, OnceLock};

const ACTION_DOWN: i32 = 0;
const ACTION_UP: i32 = 1;
const ACTION_MOVE: i32 = 2;
const ACTION_HOVER_EXIT: i32 = 10;
const BUTTON_STYLUS_PRIMARY: i32 = 32;
const SOURCE_TOUCHSCREEN: i32 = 0x1002;

const KEY_MEDIA_PLAY_PAUSE: i32 = 85;
const KEY_MEDIA_NEXT: i32 = 87;
const KEY_MEDIA_PREVIOUS: i32 = 88;
const KEY_PAGE_UP: i32 = 92;
const KEY_PAGE_DOWN: i32 = 93;
const KEY_F10: i32 = 140;

const SWIPE_STEPS: u8 = 5;
const SWIPE_STEP_MS: i64 = 14;
const DOUBLE_CLICK_MS: i64 = 280;
const LONG_PRESS_MS: i64 = 450;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Next,
    Prev,
    Profile,
}

#[derive(Default)]
pub(crate) struct ButtonMachine {
    pressed: bool,
    long_fired: bool,
    press_down_ms: i64,
    pending_clicks: u8,
    last_up_ms: i64,
}

impl ButtonMachine {
    pub(crate) fn on_button(&mut self, down: bool, now: i64) -> (Option<Action>, Option<i64>) {
        if down {
            if self.pressed {
                return (None, None);
            }
            self.pressed = true;
            self.long_fired = false;
            self.press_down_ms = now;
            return (None, Some(LONG_PRESS_MS));
        }
        if !self.pressed {
            return (None, None);
        }
        self.pressed = false;
        if self.long_fired {
            self.long_fired = false;
            self.pending_clicks = 0;
            return (None, None);
        }
        if now.saturating_sub(self.press_down_ms) >= LONG_PRESS_MS {
            self.pending_clicks = 0;
            return (Some(Action::Profile), None);
        }
        if self.pending_clicks >= 1 && now.saturating_sub(self.last_up_ms) <= DOUBLE_CLICK_MS {
            self.pending_clicks = 0;
            return (Some(Action::Prev), None);
        }
        self.pending_clicks = 1;
        self.last_up_ms = now;
        (None, Some(DOUBLE_CLICK_MS))
    }

    pub(crate) fn on_tick(&mut self, now: i64) -> Option<Action> {
        if self.pressed
            && !self.long_fired
            && now.saturating_sub(self.press_down_ms) >= LONG_PRESS_MS
        {
            self.long_fired = true;
            self.pending_clicks = 0;
            return Some(Action::Profile);
        }
        if !self.pressed
            && self.pending_clicks == 1
            && now.saturating_sub(self.last_up_ms) >= DOUBLE_CLICK_MS
        {
            self.pending_clicks = 0;
            return Some(Action::Next);
        }
        None
    }
}

pub(crate) fn map_key(keycode: i32, repeat: i32, long_press: bool) -> Option<Action> {
    match keycode {
        KEY_PAGE_DOWN | KEY_MEDIA_PLAY_PAUSE => {
            if long_press || repeat == 1 {
                Some(Action::Profile)
            } else if repeat == 0 {
                Some(Action::Next)
            } else {
                None
            }
        }
        KEY_PAGE_UP | KEY_MEDIA_NEXT if repeat == 0 => Some(Action::Prev),
        KEY_F10 | KEY_MEDIA_PREVIOUS if repeat == 0 => Some(Action::Profile),
        _ => None,
    }
}

pub(crate) fn is_handled_key(keycode: i32) -> bool {
    matches!(
        keycode,
        KEY_PAGE_DOWN
            | KEY_PAGE_UP
            | KEY_F10
            | KEY_MEDIA_PLAY_PAUSE
            | KEY_MEDIA_NEXT
            | KEY_MEDIA_PREVIOUS
    )
}

pub(crate) fn swipe_points(action: Action, w: f32, h: f32) -> (f32, f32, f32, f32) {
    match action {
        // Swipe up -> next video; swipe down -> previous video; swipe left -> creator profile.
        Action::Next => (w * 0.45, h * 0.74, w * 0.45, h * 0.22),
        Action::Prev => (w * 0.45, h * 0.24, w * 0.45, h * 0.76),
        Action::Profile => (w * 0.80, h * 0.50, w * 0.15, h * 0.50),
    }
}

struct Swipe {
    view: Obj,
    down_ms: i64,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    step: u8,
}

// Only touched on Android's main UI thread; global refs are released on completion.
struct State {
    swipe: Option<Swipe>,
    hover_view: Option<Obj>,
    button: ButtonMachine,
}
unsafe impl Send for State {}

static STATE: Mutex<State> = Mutex::new(State {
    swipe: None,
    hover_view: None,
    button: ButtonMachine {
        pressed: false,
        long_fired: false,
        press_down_ms: 0,
        pending_clicks: 0,
        last_up_ms: 0,
    },
});

fn enabled() -> bool {
    RUNTIME.get().is_none_or(Runtime::spen)
}

fn uptime(e: Env) -> Option<i64> {
    e.static_long(c"android/os/SystemClock", c"uptimeMillis", c"()J", &[])
}

fn schedule(e: Env, view: Obj, delay_ms: i64) -> Option<()> {
    let runnable = e.construct(c"rust/H", c"()V", &[])?;
    let ok = e.bool(
        view,
        c"postDelayed",
        c"(Ljava/lang/Runnable;J)Z",
        &[obj(runnable), long(delay_ms)],
    )?;
    e.drop_local(runnable);
    ok.then_some(())
}

fn dispatch_touch(e: Env, view: Obj, down_ms: i64, now: i64, action: i32, x: f32, y: f32) {
    let Some(ev) = e.static_obj(
        c"android/view/MotionEvent",
        c"obtain",
        c"(JJIFFI)Landroid/view/MotionEvent;",
        &[
            long(down_ms),
            long(now),
            int(action),
            float(x),
            float(y),
            int(0),
        ],
    ) else {
        return;
    };
    e.void(ev, c"setSource", c"(I)V", &[int(SOURCE_TOUCHSCREEN)]);
    e.bool(
        view,
        c"dispatchTouchEvent",
        c"(Landroid/view/MotionEvent;)Z",
        &[obj(ev)],
    );
    e.void(ev, c"recycle", c"()V", &[]);
    e.drop_local(ev);
}

fn start_swipe(e: Env, view: Obj, action: Action) -> Option<()> {
    let w = e.int(view, c"getWidth", c"()I", &[])? as f32;
    let h = e.int(view, c"getHeight", c"()I", &[])? as f32;
    if w < 100.0 || h < 100.0 {
        return None;
    }
    let now = uptime(e)?;
    let (x0, y0, x1, y1) = swipe_points(action, w, h);
    let global = e.global(view)?;
    {
        let Ok(mut state) = STATE.lock() else {
            e.drop_global(global);
            return None;
        };
        if let Some(old) = state.swipe.replace(Swipe {
            view: global,
            down_ms: now,
            x0,
            y0,
            x1,
            y1,
            step: 1,
        }) {
            e.drop_global(old.view);
        }
    }
    dispatch_touch(e, global, now, now, ACTION_DOWN, x0, y0);
    if schedule(e, global, SWIPE_STEP_MS).is_none() {
        if let Ok(mut state) = STATE.lock() {
            if let Some(s) = state.swipe.take() {
                e.drop_global(s.view);
            }
        }
    }
    Some(())
}

struct CachedClass(Obj);
unsafe impl Send for CachedClass {}
unsafe impl Sync for CachedClass {}

static MAIN_CLS: OnceLock<CachedClass> = OnceLock::new();
static EDIT_CLS: OnceLock<CachedClass> = OnceLock::new();

fn cached_class(slot: &OnceLock<CachedClass>, e: Env, name: &CStr) -> Option<Obj> {
    if let Some(c) = slot.get() {
        return Some(c.0);
    }
    let local = e.class(name)?;
    let global = e.global(local);
    e.drop_local(local);
    let global = global?;
    if let Err(dup) = slot.set(CachedClass(global)) {
        e.drop_global(dup.0);
    }
    Some(slot.get()?.0)
}

fn is_editing_text(e: Env, activity: Obj) -> bool {
    let Some(focus) = e.call(activity, c"getCurrentFocus", c"()Landroid/view/View;", &[]) else {
        return false;
    };
    let editing = cached_class(&EDIT_CLS, e, c"android/widget/EditText")
        .is_some_and(|cls| e.instance_of(focus, cls));
    e.drop_local(focus);
    editing
}

fn is_main_activity(e: Env, activity: Obj) -> bool {
    cached_class(&MAIN_CLS, e, c"com/ss/android/ugc/aweme/main/MainActivity")
        .is_some_and(|cls| e.instance_of(activity, cls))
}

fn decor_view(e: Env, activity: Obj) -> Option<Obj> {
    let window = e.call(activity, c"getWindow", c"()Landroid/view/Window;", &[])?;
    let view = e.call(window, c"getDecorView", c"()Landroid/view/View;", &[]);
    e.drop_local(window);
    view
}

#[no_mangle]
extern "system" fn Java_rust_H_attach(e: Env, _: Obj, activity: Obj) {
    let _ = e.frame(16, || {
        let view = decor_view(e, activity)?;
        let listener = e.construct(c"rust/H", c"()V", &[])?;
        e.void(
            view,
            c"setOnGenericMotionListener",
            c"(Landroid/view/View$OnGenericMotionListener;)V",
            &[obj(listener)],
        )
    });
}

#[no_mangle]
extern "system" fn Java_rust_H_key(e: Env, _: Obj, activity: Obj, event: Obj) -> bool {
    if !enabled() || activity.is_null() || event.is_null() {
        return false;
    }
    let mut consumed = false;
    let _ = e.frame(16, || {
        let keycode = e.int(event, c"getKeyCode", c"()I", &[])?;
        if !is_handled_key(keycode)
            || !is_main_activity(e, activity)
            || is_editing_text(e, activity)
        {
            return Some(());
        }
        consumed = true;
        let action = e.int(event, c"getAction", c"()I", &[])?;
        if action != ACTION_DOWN {
            return Some(());
        }
        let repeat = e.int(event, c"getRepeatCount", c"()I", &[]).unwrap_or(0);
        let long_press = e.bool(event, c"isLongPress", c"()Z", &[]).unwrap_or(false);
        if let Some(cmd) = map_key(keycode, repeat, long_press) {
            if let Some(view) = decor_view(e, activity) {
                start_swipe(e, view, cmd);
            }
        }
        Some(())
    });
    consumed
}

#[no_mangle]
extern "system" fn Java_rust_H_onGenericMotion(e: Env, _: Obj, view: Obj, event: Obj) -> bool {
    if !enabled() || view.is_null() || event.is_null() {
        return false;
    }
    let mut consumed = false;
    let _ = e.frame(16, || {
        let ev_action = e.int(event, c"getActionMasked", c"()I", &[])?;
        let buttons = e.int(event, c"getButtonState", c"()I", &[])?;
        let down = ev_action != ACTION_HOVER_EXIT && (buttons & BUTTON_STYLUS_PRIMARY) != 0;
        let now = uptime(e)?;
        let (trigger, delay) = {
            let Ok(mut state) = STATE.lock() else {
                return Some(());
            };
            let was_down = state.button.pressed;
            if !down && !was_down {
                return Some(());
            }
            consumed = true;
            let (trigger, delay) = state.button.on_button(down, now);
            if delay.is_some() {
                if let Some(g) = e.global(view) {
                    if let Some(old) = state.hover_view.replace(g) {
                        e.drop_global(old);
                    }
                }
            } else if !state.button.pressed && state.button.pending_clicks == 0 {
                if let Some(old) = state.hover_view.take() {
                    e.drop_global(old);
                }
            }
            (trigger, delay)
        };
        if let Some(cmd) = trigger {
            start_swipe(e, view, cmd);
        } else if let Some(ms) = delay {
            schedule(e, view, ms);
        }
        Some(())
    });
    consumed
}

#[no_mangle]
extern "system" fn Java_rust_H_run(e: Env, _: Obj) {
    let _ = e.frame(16, || {
        let now = uptime(e)?;

        // 1. Advance active swipe animation step, if any.
        let step_work = {
            let Ok(mut state) = STATE.lock() else {
                return Some(());
            };
            if let Some(s) = state.swipe.as_mut() {
                let frac = f32::from(s.step) / f32::from(SWIPE_STEPS);
                let x = s.x0 + (s.x1 - s.x0) * frac;
                let y = s.y0 + (s.y1 - s.y0) * frac;
                let done = s.step >= SWIPE_STEPS;
                let view = s.view;
                let down_ms = s.down_ms;
                if done {
                    state.swipe = None;
                } else {
                    s.step += 1;
                }
                Some((view, down_ms, x, y, done))
            } else {
                None
            }
        };
        if let Some((view, down_ms, x, y, done)) = step_work {
            dispatch_touch(e, view, down_ms, now, ACTION_MOVE, x, y);
            if done {
                dispatch_touch(e, view, down_ms, now, ACTION_UP, x, y);
                e.drop_global(view);
            } else if schedule(e, view, SWIPE_STEP_MS).is_none() {
                if let Ok(mut state) = STATE.lock() {
                    if let Some(s) = state.swipe.take() {
                        e.drop_global(s.view);
                    }
                }
            }
        }

        // 2. Check pending S Pen hover button click / hold timers.
        let pending = {
            let Ok(mut state) = STATE.lock() else {
                return Some(());
            };
            let trigger = state.button.on_tick(now);
            let view = if trigger.is_some() {
                state.hover_view.take()
            } else {
                None
            };
            (trigger, view)
        };
        if let (Some(cmd), Some(view)) = pending {
            start_swipe(e, view, cmd);
            e.drop_global(view);
        }
        Some(())
    });
}
