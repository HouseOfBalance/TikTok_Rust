#![allow(non_snake_case)]
use crate::{jni::*, preferences::*, SpenAction};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Mutex, OnceLock,
};

static COMMENT_OPEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn allow_auto_scroll(
    attached: bool,
    focused: bool,
    editing: bool,
    comment_open: bool,
    on_home: bool,
    swiping: bool,
) -> bool {
    attached && focused && !editing && !comment_open && on_home && !swiping
}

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
const DOUBLE_TAP_MS: i64 = 75;
const DOUBLE_CLICK_MS: i64 = 280;
const LONG_PRESS_MS: i64 = 450;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gesture {
    Single,
    Double,
    Hold,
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
    pub(crate) fn on_button(&mut self, down: bool, now: i64) -> (Option<Gesture>, Option<i64>) {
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
            return (Some(Gesture::Hold), None);
        }
        if self.pending_clicks >= 1 && now.saturating_sub(self.last_up_ms) <= DOUBLE_CLICK_MS {
            self.pending_clicks = 0;
            return (Some(Gesture::Double), None);
        }
        self.pending_clicks = 1;
        self.last_up_ms = now;
        (None, Some(DOUBLE_CLICK_MS))
    }

    pub(crate) fn on_tick(&mut self, now: i64) -> Option<Gesture> {
        if self.pressed
            && !self.long_fired
            && now.saturating_sub(self.press_down_ms) >= LONG_PRESS_MS
        {
            self.long_fired = true;
            self.pending_clicks = 0;
            return Some(Gesture::Hold);
        }
        if !self.pressed
            && self.pending_clicks == 1
            && now.saturating_sub(self.last_up_ms) >= DOUBLE_CLICK_MS
        {
            self.pending_clicks = 0;
            return Some(Gesture::Single);
        }
        None
    }
}

pub(crate) fn map_key(keycode: i32, repeat: i32, long_press: bool) -> Option<Gesture> {
    match keycode {
        KEY_PAGE_DOWN | KEY_MEDIA_PLAY_PAUSE => {
            if long_press || repeat == 1 {
                Some(Gesture::Hold)
            } else if repeat == 0 {
                Some(Gesture::Single)
            } else {
                None
            }
        }
        KEY_PAGE_UP | KEY_MEDIA_NEXT if repeat == 0 => Some(Gesture::Double),
        KEY_F10 | KEY_MEDIA_PREVIOUS if repeat == 0 => Some(Gesture::Hold),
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

pub(crate) fn swipe_points(action: SpenAction, w: f32, h: f32) -> (f32, f32, f32, f32) {
    match action {
        // Swipe up -> next video; swipe down -> previous video; swipe left -> creator profile.
        SpenAction::Next => (w * 0.45, h * 0.74, w * 0.45, h * 0.22),
        SpenAction::Prev => (w * 0.45, h * 0.24, w * 0.45, h * 0.76),
        SpenAction::Profile => (w * 0.80, h * 0.50, w * 0.15, h * 0.50),
        _ => (w * 0.50, h * 0.48, w * 0.50, h * 0.48),
    }
}

fn resolve_gesture(gesture: Gesture) -> SpenAction {
    match RUNTIME.get() {
        Some(r) => match gesture {
            Gesture::Single => r.spen_1x(),
            Gesture::Double => r.spen_2x(),
            Gesture::Hold => r.spen_hold(),
        },
        None => match gesture {
            Gesture::Single => SpenAction::Next,
            Gesture::Double => SpenAction::Prev,
            Gesture::Hold => SpenAction::Profile,
        },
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

struct DoubleTap {
    view: Obj,
    due_ms: i64,
    x: f32,
    y: f32,
}

// Only touched on Android's main UI thread; global refs are released on completion/replacement.
struct State {
    swipe: Option<Swipe>,
    double_tap: Option<DoubleTap>,
    hover_view: Option<Obj>,
    auto_view: Option<Obj>,
    auto_activity: Option<Obj>,
    auto_due_ms: i64,
    button: ButtonMachine,
}
unsafe impl Send for State {}

static STATE: Mutex<State> = Mutex::new(State {
    swipe: None,
    double_tap: None,
    hover_view: None,
    auto_view: None,
    auto_activity: None,
    auto_due_ms: 0,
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

struct SpenIds {
    clock: Option<(Obj, MethodId)>,
    action_masked: Option<MethodId>,
    button_state: Option<MethodId>,
    key_code: Option<MethodId>,
    key_action: Option<MethodId>,
    repeat_count: Option<MethodId>,
    long_press: Option<MethodId>,
}
unsafe impl Send for SpenIds {}
unsafe impl Sync for SpenIds {}

static SPEN_IDS: OnceLock<SpenIds> = OnceLock::new();

fn spen_ids(e: Env) -> &'static SpenIds {
    if let Some(ids) = SPEN_IDS.get() {
        return ids;
    }
    let clock = e.class(c"android/os/SystemClock").and_then(|local| {
        let global = e.global(local);
        e.drop_local(local);
        let global = global?;
        match e.static_method_id(global, c"uptimeMillis", c"()J") {
            Some(m) => Some((global, m)),
            None => {
                e.drop_global(global);
                None
            }
        }
    });
    let motion = e.class(c"android/view/MotionEvent");
    let action_masked = motion.and_then(|c| e.method_id(c, c"getActionMasked", c"()I"));
    let button_state = motion.and_then(|c| e.method_id(c, c"getButtonState", c"()I"));
    if let Some(c) = motion {
        e.drop_local(c);
    }
    let key = e.class(c"android/view/KeyEvent");
    let key_code = key.and_then(|c| e.method_id(c, c"getKeyCode", c"()I"));
    let key_action = key.and_then(|c| e.method_id(c, c"getAction", c"()I"));
    let repeat_count = key.and_then(|c| e.method_id(c, c"getRepeatCount", c"()I"));
    let long_press = key.and_then(|c| e.method_id(c, c"isLongPress", c"()Z"));
    if let Some(c) = key {
        e.drop_local(c);
    }
    let resolved = SpenIds {
        clock,
        action_masked,
        button_state,
        key_code,
        key_action,
        repeat_count,
        long_press,
    };
    if let Err(dup) = SPEN_IDS.set(resolved) {
        if let Some((c, _)) = dup.clock {
            e.drop_global(c);
        }
    }
    SPEN_IDS.get().expect("SPEN_IDS initialized")
}

fn uptime(e: Env) -> Option<i64> {
    let (cls, mid) = spen_ids(e).clock?;
    e.call_static_long_id(cls, mid, &[])
}

fn schedule(e: Env, view: Obj, delay_ms: i64) -> Option<()> {
    let runnable = shared_runnable(e)?;
    let ok = e.bool(
        view,
        c"postDelayed",
        c"(Ljava/lang/Runnable;J)Z",
        &[obj(runnable), long(delay_ms)],
    )?;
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

fn tap_once(e: Env, view: Obj, x: f32, y: f32) -> Option<i64> {
    let now = uptime(e)?;
    dispatch_touch(e, view, now, now, ACTION_DOWN, x, y);
    dispatch_touch(e, view, now, now + 10, ACTION_UP, x, y);
    Some(now)
}

fn start_swipe(e: Env, view: Obj, action: SpenAction) -> Option<()> {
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

fn perform_action(e: Env, view: Obj, action: SpenAction) {
    match action {
        SpenAction::Next | SpenAction::Prev | SpenAction::Profile => {
            start_swipe(e, view, action);
        }
        SpenAction::Pause => {
            let (Some(w), Some(h)) = (
                e.int(view, c"getWidth", c"()I", &[]),
                e.int(view, c"getHeight", c"()I", &[]),
            ) else {
                return;
            };
            if w >= 100 && h >= 100 {
                let _ = tap_once(e, view, w as f32 * 0.50, h as f32 * 0.48);
            }
        }
        SpenAction::Like => {
            let (Some(w), Some(h)) = (
                e.int(view, c"getWidth", c"()I", &[]),
                e.int(view, c"getHeight", c"()I", &[]),
            ) else {
                return;
            };
            if w < 100 || h < 100 {
                return;
            }
            let (x, y) = (w as f32 * 0.50, h as f32 * 0.48);
            let Some(now) = tap_once(e, view, x, y) else {
                return;
            };
            let Some(global) = e.global(view) else {
                return;
            };
            if let Ok(mut state) = STATE.lock() {
                if let Some(old) = state.double_tap.replace(DoubleTap {
                    view: global,
                    due_ms: now + DOUBLE_TAP_MS,
                    x,
                    y,
                }) {
                    e.drop_global(old.view);
                }
            } else {
                e.drop_global(global);
                return;
            }
            if schedule(e, global, DOUBLE_TAP_MS).is_none() {
                if let Ok(mut state) = STATE.lock() {
                    if let Some(dt) = state.double_tap.take() {
                        e.drop_global(dt.view);
                    }
                }
            }
        }
        SpenAction::ToggleAutoScroll => {
            if let Some(r) = RUNTIME.get() {
                let next = !r.auto_scroll();
                r.set_auto_scroll(e, next);
                sync_auto_scroll(e, None, view);
            }
        }
        SpenAction::ClearMode => {
            let on = crate::dock::toggle_clear_mode(e);
            if let Some(r) = RUNTIME.get() {
                crate::settings::toast(
                    e,
                    r.app,
                    if on {
                        "Clear Mode: ON"
                    } else {
                        "Clear Mode: OFF"
                    },
                );
            }
        }
        SpenAction::Off => {}
    }
}

fn sync_auto_scroll(e: Env, activity: Option<Obj>, view: Obj) {
    let enabled = RUNTIME.get().is_some_and(Runtime::auto_scroll);
    let secs = RUNTIME
        .get()
        .map_or(DEFAULT_AUTO_SCROLL_SEC, Runtime::auto_scroll_sec);
    let interval_ms = i64::from(secs) * 1000;
    let Some(now) = uptime(e) else {
        return;
    };
    let scheduled_view = {
        let Ok(mut state) = STATE.lock() else {
            return;
        };
        if let Some(g) = e.global(view) {
            if let Some(old) = state.auto_view.replace(g) {
                e.drop_global(old);
            }
        }
        if let Some(act) = activity {
            if let Some(g) = e.global(act) {
                if let Some(old) = state.auto_activity.replace(g) {
                    e.drop_global(old);
                }
            }
        }
        // secs == 0 means event-driven smart Auto-Scroll on video end (no background timer).
        if enabled && interval_ms > 0 {
            state.auto_due_ms = now + interval_ms;
            state.auto_view
        } else {
            state.auto_due_ms = 0;
            None
        }
    };
    if let Some(v) = scheduled_view {
        let _ = schedule(e, v, interval_ms);
    }
}

#[no_mangle]
extern "system" fn Java_rust_H_commentShow(_: Env, _: Obj) {
    COMMENT_OPEN.store(true, Relaxed);
}

#[no_mangle]
extern "system" fn Java_rust_H_commentHide(_: Env, _: Obj) {
    COMMENT_OPEN.store(false, Relaxed);
}

#[no_mangle]
extern "system" fn Java_rust_H_videoEnded(e: Env, _: Obj) {
    if !RUNTIME
        .get()
        .is_some_and(|r| r.auto_scroll() && r.auto_scroll_sec() == 0)
    {
        return;
    }
    let _ = e.frame(12, || {
        let (view, activity, swiping) = {
            let Ok(state) = STATE.lock() else {
                return Some(());
            };
            (state.auto_view?, state.auto_activity, state.swipe.is_some())
        };
        let attached = e
            .bool(view, c"isAttachedToWindow", c"()Z", &[])
            .unwrap_or(false);
        let focused = e
            .bool(view, c"hasWindowFocus", c"()Z", &[])
            .unwrap_or(false);
        let editing = activity.is_some_and(|act| is_editing_text(e, act));
        if allow_auto_scroll(
            attached,
            focused,
            editing,
            COMMENT_OPEN.load(Relaxed),
            crate::dock::is_on_home_feed(),
            swiping,
        ) {
            start_swipe(e, view, SpenAction::Next);
        }
        Some(())
    });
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
    COMMENT_OPEN.store(false, Relaxed);
    let _ = e.frame(24, || {
        let view = decor_view(e, activity)?;
        let listener = e.construct(c"rust/H", c"()V", &[])?;
        e.void(
            view,
            c"setOnGenericMotionListener",
            c"(Landroid/view/View$OnGenericMotionListener;)V",
            &[obj(listener)],
        );
        crate::dock::attach(e, activity, view);
        sync_auto_scroll(e, Some(activity), view);
        Some(())
    });
}

#[no_mangle]
extern "system" fn Java_rust_H_key(e: Env, _: Obj, activity: Obj, event: Obj) -> bool {
    if !enabled() || activity.is_null() || event.is_null() {
        return false;
    }
    let ids = spen_ids(e);
    let Some(keycode) = ids.key_code.and_then(|m| e.call_int_id(event, m, &[])) else {
        return false;
    };
    if !is_handled_key(keycode) {
        return false;
    }
    let mut consumed = false;
    let _ = e.frame(16, || {
        if !is_main_activity(e, activity) || is_editing_text(e, activity) {
            return Some(());
        }
        consumed = true;
        let action = e.call_int_id(event, ids.key_action?, &[])?;
        if action != ACTION_DOWN {
            return Some(());
        }
        let repeat = ids
            .repeat_count
            .and_then(|m| e.call_int_id(event, m, &[]))
            .unwrap_or(0);
        let long_press = ids
            .long_press
            .and_then(|m| e.call_bool_id(event, m, &[]))
            .unwrap_or(false);
        if let Some(gesture) = map_key(keycode, repeat, long_press) {
            if let Some(view) = decor_view(e, activity) {
                perform_action(e, view, resolve_gesture(gesture));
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
    let ids = spen_ids(e);
    let (Some(ev_action), Some(buttons)) = (
        ids.action_masked.and_then(|m| e.call_int_id(event, m, &[])),
        ids.button_state.and_then(|m| e.call_int_id(event, m, &[])),
    ) else {
        return false;
    };
    let down = ev_action != ACTION_HOVER_EXIT && (buttons & BUTTON_STYLUS_PRIMARY) != 0;
    let mut consumed = false;
    let _ = e.frame(16, || {
        let (trigger, delay) = {
            let Ok(mut state) = STATE.lock() else {
                return Some(());
            };
            let was_down = state.button.pressed;
            if !down && !was_down {
                return Some(());
            }
            let now = uptime(e)?;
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
        if let Some(gesture) = trigger {
            perform_action(e, view, resolve_gesture(gesture));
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

        // 0. Advance Liquid Glass dock water-drop physics & top/bottom chrome sync.
        crate::dock::tick(e, now);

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

        // 2. Complete pending second tap for S Pen double-tap Like.
        let second_tap = {
            let Ok(mut state) = STATE.lock() else {
                return Some(());
            };
            if state.double_tap.as_ref().is_some_and(|dt| now >= dt.due_ms) {
                state.double_tap.take()
            } else {
                None
            }
        };
        if let Some(dt) = second_tap {
            let _ = tap_once(e, dt.view, dt.x, dt.y);
            e.drop_global(dt.view);
        }

        // 3. Check pending S Pen hover button click / hold timers.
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
        if let (Some(gesture), Some(view)) = pending {
            perform_action(e, view, resolve_gesture(gesture));
            e.drop_global(view);
        }

        // 4. Advance fixed-interval Auto-Scroll timer if enabled and MainActivity is active.
        let auto_due = {
            let Ok(mut state) = STATE.lock() else {
                return Some(());
            };
            let secs = RUNTIME
                .get()
                .filter(|r| r.auto_scroll())
                .map_or(0, Runtime::auto_scroll_sec);
            if secs > 0 && state.auto_due_ms > 0 && now >= state.auto_due_ms {
                let interval_ms = i64::from(secs) * 1000;
                state.auto_due_ms = now + interval_ms;
                Some((state.auto_view, state.auto_activity, interval_ms))
            } else {
                None
            }
        };
        if let Some((Some(view), activity, interval_ms)) = auto_due {
            let attached = e
                .bool(view, c"isAttachedToWindow", c"()Z", &[])
                .unwrap_or(false);
            let focused = e
                .bool(view, c"hasWindowFocus", c"()Z", &[])
                .unwrap_or(false);
            if !attached {
                if let Ok(mut state) = STATE.lock() {
                    state.auto_due_ms = 0;
                }
            } else {
                let editing = activity.is_some_and(|act| is_editing_text(e, act));
                let swiping = STATE.lock().is_ok_and(|s| s.swipe.is_some());
                if allow_auto_scroll(
                    attached,
                    focused,
                    editing,
                    COMMENT_OPEN.load(Relaxed),
                    crate::dock::is_on_home_feed(),
                    swiping,
                ) {
                    start_swipe(e, view, SpenAction::Next);
                }
                let _ = schedule(e, view, interval_ms);
            }
        }
        Some(())
    });
}
