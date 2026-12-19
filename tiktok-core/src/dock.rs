#![allow(non_snake_case)]
use crate::{
    jni::*,
    preferences::{shared_runnable, Runtime, DEFAULT_BOTTOM_LIFT, RUNTIME},
    settings::dp,
};
use std::ptr::null_mut;
use std::sync::{Mutex, OnceLock};

pub(crate) const TAB_COUNT: usize = 4;
const TAB_LABELS: [&str; TAB_COUNT] = ["Trang chủ", "Cửa hàng", "Hộp thư", "Hồ sơ"];

const DOCK_ROOT_ID: i32 = 0x009e10;
const DOCK_DROP_ID: i32 = 0x009e11;
const DOCK_TOGGLE_ID: i32 = 0x009e12;
const DOCK_TAB_BASE: i32 = 0x009e20;

const GRAVITY_BOTTOM_LEFT: i32 = 83; // Gravity.BOTTOM | Gravity.LEFT
const GRAVITY_BOTTOM_RIGHT: i32 = 85; // Gravity.BOTTOM | Gravity.RIGHT
const GRAVITY_CENTER: i32 = 17;
const GRAVITY_LEFT_CENTER_V: i32 = 19; // Gravity.LEFT | Gravity.CENTER_VERTICAL
const HAPTIC_KEYBOARD_TAP: i32 = 3;
const ACTION_DOWN: i32 = 0;
const ACTION_UP: i32 = 1;
const ACTION_MOVE: i32 = 2;
const ACTION_CANCEL: i32 = 3;

const ANIM_STEP_MS: i64 = 16;
const CHROME_SYNC_MS: i64 = 1500;

// Adaptive Liquid Glass palettes across 3 translucency styles (0=Crystal, 1=Balanced, 2=Frosted).
struct GlassPalette {
    glass: [i32; 3],
    glass_rim: i32,
    drop: [i32; 3],
    drop_rim: i32,
    tab_active: i32,
    tab_idle: i32,
    shadow: i32,
}

const DARK_GLASS: [GlassPalette; 3] = [
    // 0: Crystal (ultra-clear specular glass)
    GlassPalette {
        glass: [
            0x2EFFFFFF_u32 as i32,
            0x1A0F1420_u32 as i32,
            0x2C0A0D16_u32 as i32,
        ],
        glass_rim: 0x6EFFFFFF_u32 as i32,
        drop: [
            0x4EFFFFFF_u32 as i32,
            0x24FFFFFF_u32 as i32,
            0x1ACBD5E1_u32 as i32,
        ],
        drop_rim: 0xB8FFFFFF_u32 as i32,
        tab_active: 0xFFFFFFFF_u32 as i32,
        tab_idle: 0xCCFFFFFF_u32 as i32,
        shadow: 0x88000000_u32 as i32,
    },
    // 1: Balanced (medium translucent smoke)
    GlassPalette {
        glass: [
            0x42FFFFFF_u32 as i32,
            0x360F1420_u32 as i32,
            0x4C0A0D16_u32 as i32,
        ],
        glass_rim: 0x80FFFFFF_u32 as i32,
        drop: [
            0x62FFFFFF_u32 as i32,
            0x36FFFFFF_u32 as i32,
            0x2ACBD5E1_u32 as i32,
        ],
        drop_rim: 0xCCFFFFFF_u32 as i32,
        tab_active: 0xFFFFFFFF_u32 as i32,
        tab_idle: 0xD8FFFFFF_u32 as i32,
        shadow: 0x99000000_u32 as i32,
    },
    // 2: Frosted (high-contrast frost)
    GlassPalette {
        glass: [
            0x58FFFFFF_u32 as i32,
            0x5E0F1420_u32 as i32,
            0x780A0D16_u32 as i32,
        ],
        glass_rim: 0x98FFFFFF_u32 as i32,
        drop: [
            0x78FFFFFF_u32 as i32,
            0x4AFFFFFF_u32 as i32,
            0x38CBD5E1_u32 as i32,
        ],
        drop_rim: 0xE6FFFFFF_u32 as i32,
        tab_active: 0xFFFFFFFF_u32 as i32,
        tab_idle: 0xE6FFFFFF_u32 as i32,
        shadow: 0xAA000000_u32 as i32,
    },
];

const LIGHT_GLASS: [GlassPalette; 3] = [
    // 0: Crystal
    GlassPalette {
        glass: [
            0x200F172A_u32 as i32,
            0x160F172A_u32 as i32,
            0x280F172A_u32 as i32,
        ],
        glass_rim: 0x380F172A_u32 as i32,
        drop: [
            0xCCFFFFFF_u32 as i32,
            0x8CFFFFFF_u32 as i32,
            0x9EE2E8F0_u32 as i32,
        ],
        drop_rim: 0xF0FFFFFF_u32 as i32,
        tab_active: 0xFF0F172A_u32 as i32,
        tab_idle: 0xCC1E293B_u32 as i32,
        shadow: 0,
    },
    // 1: Balanced
    GlassPalette {
        glass: [
            0x320F172A_u32 as i32,
            0x260F172A_u32 as i32,
            0x3C0F172A_u32 as i32,
        ],
        glass_rim: 0x4C0F172A_u32 as i32,
        drop: [
            0xDEFFFFFF_u32 as i32,
            0xACFFFFFF_u32 as i32,
            0xB8E2E8F0_u32 as i32,
        ],
        drop_rim: 0xFFFFFFFF_u32 as i32,
        tab_active: 0xFF0F172A_u32 as i32,
        tab_idle: 0xD81E293B_u32 as i32,
        shadow: 0,
    },
    // 2: Frosted
    GlassPalette {
        glass: [
            0x4A0F172A_u32 as i32,
            0x3E0F172A_u32 as i32,
            0x560F172A_u32 as i32,
        ],
        glass_rim: 0x620F172A_u32 as i32,
        drop: [
            0xF2FFFFFF_u32 as i32,
            0xD4FFFFFF_u32 as i32,
            0xDCE2E8F0_u32 as i32,
        ],
        drop_rim: 0xFFFFFFFF_u32 as i32,
        tab_active: 0xFF0F172A_u32 as i32,
        tab_idle: 0xE60F172A_u32 as i32,
        shadow: 0,
    },
];

fn palette(light: bool, style: u8) -> &'static GlassPalette {
    let idx = usize::from(style.min(2));
    if light {
        &LIGHT_GLASS[idx]
    } else {
        &DARK_GLASS[idx]
    }
}

fn current_bottom_lift() -> u32 {
    RUNTIME
        .get()
        .map_or(DEFAULT_BOTTOM_LIFT, Runtime::bottom_lift)
}

fn current_glass_style() -> u8 {
    RUNTIME.get().map_or(0, Runtime::glass_style)
}

// Compute sleek (dock_h, bottom_margin) seated cleanly inside stock #osm below video caption & seekbar.
pub(crate) fn compute_dock_bounds(
    decor_h: i32,
    bar_y: i32,
    bar_h: i32,
    density: f32,
) -> (i32, i32) {
    let min_h = dp(density, 38.0);
    let max_h = dp(density, 44.0);
    let dock_h = (bar_h - dp(density, 8.0)).clamp(min_h, max_h);
    let inset_below = (decor_h - (bar_y + bar_h)).max(0);
    let slack = (bar_h - dock_h).max(0);
    let bottom_margin = inset_below + (slack / 3).max(dp(density, 2.0));
    (dock_h, bottom_margin)
}

// Compute horizontal layout: dock shifted left so bottom-right corner stays free for the hidden toggle.
// Returns (left_margin, dock_w, toggle_w, right_margin).
pub(crate) fn compute_dock_layout(sw: i32, density: f32) -> (i32, i32, i32, i32) {
    let left_margin = dp(density, 10.0);
    let right_margin = dp(density, 6.0);
    let toggle_w = dp(density, 56.0);
    let gap = dp(density, 6.0);
    let avail = sw - left_margin - right_margin - toggle_w - gap;
    let dock_w = avail.min(dp(density, 344.0)).max(dp(density, 232.0));
    (left_margin, dock_w, toggle_w, right_margin)
}

// Compute downward shift (px) applied to feed seekbar + interact overlay when dock is hidden.
// Keeps `lift_dp` above the bottom edge (default 17dp), smoothly returning to 0px as dock opens.
pub(crate) fn compute_feed_shift(reveal: f32, bar_h: i32, lift_dp: u32, density: f32) -> f32 {
    let base_h = if bar_h > 0 { bar_h } else { dp(density, 49.0) };
    let keep_above = dp(density, lift_dp as f32);
    let max_shift = (base_h - keep_above).clamp(dp(density, 8.0), dp(density, 42.0)) as f32;
    max_shift * (1.0 - reveal.clamp(0.0, 1.0))
}

pub(crate) fn step_reveal(cur: f32, expanded: bool, dt: f32) -> (f32, bool) {
    let target = if expanded { 1.0_f32 } else { 0.0_f32 };
    let dt = dt.clamp(0.004, 0.040);
    let next = cur + (target - cur) * (dt * 18.0).min(1.0);
    if (target - next).abs() < 0.008 {
        (target, false)
    } else {
        (next, true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DropletState {
    pub x: f32,
    pub vel: f32,
    pub target: f32,
    pub dragging: bool,
    pub active: usize,
    pub hovered: usize,
}

impl Default for DropletState {
    fn default() -> Self {
        Self {
            x: 0.0,
            vel: 0.0,
            target: 0.0,
            dragging: false,
            active: 0,
            hovered: 0,
        }
    }
}

impl DropletState {
    pub(crate) fn on_down(&mut self, touch_x: f32, dock_w: f32, pad_x: f32) {
        let (pos, idx) = slot_for_x(touch_x, dock_w, pad_x);
        self.dragging = true;
        self.target = pos;
        self.hovered = idx;
    }

    pub(crate) fn on_move(&mut self, touch_x: f32, dock_w: f32, pad_x: f32) -> bool {
        if !self.dragging {
            return false;
        }
        let (pos, idx) = slot_for_x(touch_x, dock_w, pad_x);
        self.target = pos;
        let changed = self.hovered != idx;
        self.hovered = idx;
        changed
    }

    pub(crate) fn on_up(
        &mut self,
        touch_x: f32,
        dock_w: f32,
        pad_x: f32,
        commit: bool,
    ) -> Option<usize> {
        if !self.dragging {
            return None;
        }
        self.dragging = false;
        if commit {
            let (_, idx) = slot_for_x(touch_x, dock_w, pad_x);
            self.active = idx;
            self.hovered = idx;
            self.target = idx as f32;
            Some(idx)
        } else {
            self.hovered = self.active;
            self.target = self.active as f32;
            None
        }
    }

    pub(crate) fn snap_to(&mut self, idx: usize) {
        let idx = idx.min(TAB_COUNT - 1);
        if self.dragging {
            return;
        }
        self.active = idx;
        self.hovered = idx;
        self.target = idx as f32;
    }

    // Critically damped / gently elastic liquid spring. Returns (scale_x, scale_y, running).
    pub(crate) fn step(&mut self, dt: f32) -> (f32, f32, bool) {
        let dt = dt.clamp(0.004, 0.040);
        let (k, damp) = if self.dragging {
            (320.0_f32, 28.0_f32)
        } else {
            (215.0_f32, 22.0_f32)
        };
        let disp = self.target - self.x;
        let acc = disp * k - self.vel * damp;
        self.vel += acc * dt;
        self.x = (self.x + self.vel * dt).clamp(-0.18, (TAB_COUNT - 1) as f32 + 0.18);

        let speed = self.vel.abs();
        if self.dragging {
            let stretch = (speed * 0.030).min(0.24);
            let sx = 1.07 + stretch;
            let sy = (1.06 - stretch * 0.42).max(0.86);
            return (sx, sy, true);
        }
        if disp.abs() < 0.0025 && speed < 0.015 {
            self.x = self.target;
            self.vel = 0.0;
            return (1.0, 1.0, false);
        }
        let stretch = (speed * 0.034).min(0.26);
        let sx = 1.0 + stretch;
        let sy = (1.0 - stretch * 0.40).max(0.86);
        (sx, sy, true)
    }
}

pub(crate) fn slot_for_x(touch_x: f32, dock_w: f32, pad_x: f32) -> (f32, usize) {
    let inner = (dock_w - 2.0 * pad_x).max(1.0);
    let slot_w = inner / TAB_COUNT as f32;
    let rel = (touch_x - pad_x) / slot_w;
    let continuous = (rel - 0.5).clamp(0.0, (TAB_COUNT - 1) as f32);
    let idx = (rel.floor() as isize).clamp(0, (TAB_COUNT - 1) as isize) as usize;
    (continuous, idx)
}

pub(crate) fn match_stock_tab_slot(label: &str) -> Option<usize> {
    let l = label.trim().to_lowercase();
    if l.is_empty() {
        return None;
    }
    if l.contains("trang chủ") || l.contains("home") || l.contains("for you") {
        Some(0)
    } else if l.contains("cửa hàng") || l.contains("shop") || l.contains("mall") {
        Some(1)
    } else if l.contains("hộp thư") || l.contains("inbox") || l.contains("notif") {
        Some(2)
    } else if l.contains("hồ sơ") || l.contains("profile") || l == "me" {
        Some(3)
    } else {
        None
    }
}

pub(crate) fn is_expired_story_banner(text: &str) -> bool {
    let l = text.to_lowercase();
    (l.contains("nhật ký") || l.contains("story") || l.contains("stories"))
        && (l.contains("hết hạn")
            || l.contains("expired")
            || l.contains("riêng tư")
            || l.contains("private"))
}

pub(crate) fn is_profile_clutter_pill(text: &str) -> bool {
    let l = text.to_lowercase();
    if l.contains("đơn hàng") || l.contains("order") {
        return false;
    }
    l.contains("tiktok studio") || l.contains("creator") || l.contains("nhà sáng tạo")
}

#[derive(Clone, Copy)]
struct ResIds {
    resolved: bool,
    v3t: i32,
    cv1: i32,
    osm: i32,
    seek: [i32; 4],
    vvg: i32,
    widget_container: i32,
    lqz: i32,
    aqw: i32,
    aqx: i32,
}

const EMPTY_RES: ResIds = ResIds {
    resolved: false,
    v3t: 0,
    cv1: 0,
    osm: 0,
    seek: [0; 4],
    vvg: 0,
    widget_container: 0,
    lqz: 0,
    aqw: 0,
    aqx: 0,
};

// Process-lifetime JNI method/class cache for zero-lookup 60fps dock animation & chrome sync.
struct ViewIds {
    view_cls: Obj,
    vg_cls: Obj,
    tv_cls: Option<Obj>,
    find_view_by_id: Option<MethodId>,
    get_parent: Option<MethodId>,
    set_tx: Option<MethodId>,
    set_ty: Option<MethodId>,
    set_sx: Option<MethodId>,
    set_sy: Option<MethodId>,
    set_alpha: Option<MethodId>,
    set_vis: Option<MethodId>,
    get_vis: Option<MethodId>,
    is_shown: Option<MethodId>,
    is_selected: Option<MethodId>,
    is_attached: Option<MethodId>,
    has_focus: Option<MethodId>,
    post_delayed: Option<MethodId>,
    child_count: Option<MethodId>,
    child_at: Option<MethodId>,
}
unsafe impl Send for ViewIds {}
unsafe impl Sync for ViewIds {}

static VIEW_IDS: OnceLock<ViewIds> = OnceLock::new();

fn view_ids(e: Env) -> Option<&'static ViewIds> {
    if let Some(ids) = VIEW_IDS.get() {
        return Some(ids);
    }
    let global_cls = |name: &CStr| -> Option<Obj> {
        let local = e.class(name)?;
        let global = e.global(local);
        e.drop_local(local);
        global
    };
    let view_cls = global_cls(c"android/view/View")?;
    let Some(vg_cls) = global_cls(c"android/view/ViewGroup") else {
        e.drop_global(view_cls);
        return None;
    };
    let tv_cls = global_cls(c"android/widget/TextView");
    let resolved = ViewIds {
        view_cls,
        vg_cls,
        tv_cls,
        find_view_by_id: e.method_id(view_cls, c"findViewById", c"(I)Landroid/view/View;"),
        get_parent: e.method_id(view_cls, c"getParent", c"()Landroid/view/ViewParent;"),
        set_tx: e.method_id(view_cls, c"setTranslationX", c"(F)V"),
        set_ty: e.method_id(view_cls, c"setTranslationY", c"(F)V"),
        set_sx: e.method_id(view_cls, c"setScaleX", c"(F)V"),
        set_sy: e.method_id(view_cls, c"setScaleY", c"(F)V"),
        set_alpha: e.method_id(view_cls, c"setAlpha", c"(F)V"),
        set_vis: e.method_id(view_cls, c"setVisibility", c"(I)V"),
        get_vis: e.method_id(view_cls, c"getVisibility", c"()I"),
        is_shown: e.method_id(view_cls, c"isShown", c"()Z"),
        is_selected: e.method_id(view_cls, c"isSelected", c"()Z"),
        is_attached: e.method_id(view_cls, c"isAttachedToWindow", c"()Z"),
        has_focus: e.method_id(view_cls, c"hasWindowFocus", c"()Z"),
        post_delayed: e.method_id(view_cls, c"postDelayed", c"(Ljava/lang/Runnable;J)Z"),
        child_count: e.method_id(vg_cls, c"getChildCount", c"()I"),
        child_at: e.method_id(vg_cls, c"getChildAt", c"(I)Landroid/view/View;"),
    };
    if let Err(dup) = VIEW_IDS.set(resolved) {
        e.drop_global(dup.view_cls);
        e.drop_global(dup.vg_cls);
        if let Some(c) = dup.tv_cls {
            e.drop_global(c);
        }
    }
    VIEW_IDS.get()
}

impl ViewIds {
    fn find(&self, e: Env, root: Obj, id: i32) -> Option<Obj> {
        if id == 0 {
            return None;
        }
        e.call_obj_id(root, self.find_view_by_id?, &[int(id)])
    }
    fn set_vis(&self, e: Env, v: Obj, vis: i32) {
        if let Some(m) = self.set_vis {
            let _ = e.call_void_id(v, m, &[int(vis)]);
        }
    }
    fn vis(&self, e: Env, v: Obj) -> i32 {
        self.get_vis
            .and_then(|m| e.call_int_id(v, m, &[]))
            .unwrap_or(8)
    }
    fn set_alpha(&self, e: Env, v: Obj, a: f32) {
        if let Some(m) = self.set_alpha {
            let _ = e.call_void_id(v, m, &[float(a)]);
        }
    }
    fn set_tx(&self, e: Env, v: Obj, x: f32) {
        if let Some(m) = self.set_tx {
            let _ = e.call_void_id(v, m, &[float(x)]);
        }
    }
    fn set_ty(&self, e: Env, v: Obj, y: f32) {
        if let Some(m) = self.set_ty {
            let _ = e.call_void_id(v, m, &[float(y)]);
        }
    }
    fn set_sx(&self, e: Env, v: Obj, s: f32) {
        if let Some(m) = self.set_sx {
            let _ = e.call_void_id(v, m, &[float(s)]);
        }
    }
    fn set_sy(&self, e: Env, v: Obj, s: f32) {
        if let Some(m) = self.set_sy {
            let _ = e.call_void_id(v, m, &[float(s)]);
        }
    }
    fn child_count(&self, e: Env, v: Obj) -> i32 {
        self.child_count
            .and_then(|m| e.call_int_id(v, m, &[]))
            .unwrap_or(0)
    }
    fn child_at(&self, e: Env, v: Obj, idx: i32) -> Option<Obj> {
        e.call_obj_id(v, self.child_at?, &[int(idx)])
    }
}

struct DockState {
    decor: Option<Obj>,
    dock: Option<Obj>,
    drop: Option<Obj>,
    toggle: Option<Obj>,
    tabs: [Option<Obj>; TAB_COUNT],
    stock_bar: Option<Obj>,
    stock_tabs: [Option<Obj>; TAB_COUNT],
    density: f32,
    pad_px: f32,
    left_margin_px: i32,
    dock_w_px: f32,
    dock_h_px: i32,
    toggle_w_px: i32,
    right_margin_px: i32,
    bottom_margin_px: i32,
    bar_h_px: i32,
    res: ResIds,
    stock_visible: bool,
    expanded: bool,
    reveal: f32,
    night_mode: bool,
    light_mode: bool,
    glass_style: u8,
    bottom_lift: u32,
    clear_mode: bool,
    animating: bool,
    last_tick_ms: i64,
    next_sync_ms: i64,
    droplet: DropletState,
}
unsafe impl Send for DockState {}

static DOCK: Mutex<DockState> = Mutex::new(DockState {
    decor: None,
    dock: None,
    drop: None,
    toggle: None,
    tabs: [None; TAB_COUNT],
    stock_bar: None,
    stock_tabs: [None; TAB_COUNT],
    density: 2.5,
    pad_px: 9.0,
    left_margin_px: 25,
    dock_w_px: 760.0,
    dock_h_px: 100,
    toggle_w_px: 130,
    right_margin_px: 20,
    bottom_margin_px: 45,
    bar_h_px: 0,
    res: EMPTY_RES,
    stock_visible: true,
    expanded: false,
    reveal: 0.0,
    night_mode: false,
    light_mode: false,
    glass_style: 0,
    bottom_lift: DEFAULT_BOTTOM_LIFT,
    clear_mode: false,
    animating: false,
    last_tick_ms: 0,
    next_sync_ms: 0,
    droplet: DropletState {
        x: 0.0,
        vel: 0.0,
        target: 0.0,
        dragging: false,
        active: 0,
        hovered: 0,
    },
});

fn ui_enabled() -> bool {
    RUNTIME.get().is_none_or(|r| r.config.ui)
}

pub(crate) fn is_on_home_feed() -> bool {
    if !ui_enabled() {
        return true;
    }
    DOCK.lock()
        .map(|s| {
            s.decor.is_none() || (s.stock_visible && s.droplet.active == 0 && !s.droplet.dragging)
        })
        .unwrap_or(true)
}

fn drop_refs(e: Env, s: &mut DockState) {
    for r in [
        s.decor.take(),
        s.dock.take(),
        s.drop.take(),
        s.toggle.take(),
        s.stock_bar.take(),
    ]
    .into_iter()
    .flatten()
    {
        e.drop_global(r);
    }
    for slot in &mut s.tabs {
        if let Some(r) = slot.take() {
            e.drop_global(r);
        }
    }
    for slot in &mut s.stock_tabs {
        if let Some(r) = slot.take() {
            e.drop_global(r);
        }
    }
}

fn set_gradient_bg(e: Env, view: Obj, stops: &[i32; 3], stroke: i32, radius: f32, stroke_w: i32) {
    let Some(colors) = e.int_array(stops) else {
        return;
    };
    let Some(orient) = e.static_field(
        c"android/graphics/drawable/GradientDrawable$Orientation",
        c"TOP_BOTTOM",
        c"Landroid/graphics/drawable/GradientDrawable$Orientation;",
    ) else {
        e.drop_local(colors);
        return;
    };
    let bg = e.construct(
        c"android/graphics/drawable/GradientDrawable",
        c"(Landroid/graphics/drawable/GradientDrawable$Orientation;[I)V",
        &[obj(orient), obj(colors)],
    );
    e.drop_local(orient);
    e.drop_local(colors);
    let Some(bg) = bg else {
        return;
    };
    e.void(bg, c"setCornerRadius", c"(F)V", &[float(radius)]);
    if stroke_w > 0 {
        e.void(bg, c"setStroke", c"(II)V", &[int(stroke_w), int(stroke)]);
    }
    e.void(
        view,
        c"setBackground",
        c"(Landroid/graphics/drawable/Drawable;)V",
        &[obj(bg)],
    );
    e.drop_local(bg);
}

fn apply_glass_theme(
    e: Env,
    dock: Obj,
    drop: Obj,
    dock_h: i32,
    pad: i32,
    density: f32,
    p: &GlassPalette,
) {
    let stroke_w = dp(density, 1.0).max(1);
    let drop_h = (dock_h - pad * 2).max(1);
    set_gradient_bg(
        e,
        dock,
        &p.glass,
        p.glass_rim,
        dock_h as f32 * 0.5,
        stroke_w,
    );
    set_gradient_bg(e, drop, &p.drop, p.drop_rim, drop_h as f32 * 0.5, stroke_w);
}

fn is_night_mode(e: Env, ctx: Obj) -> bool {
    let Some(res) = e.call(
        ctx,
        c"getResources",
        c"()Landroid/content/res/Resources;",
        &[],
    ) else {
        return false;
    };
    let night = e
        .call(
            res,
            c"getConfiguration",
            c"()Landroid/content/res/Configuration;",
            &[],
        )
        .and_then(|cfg| {
            let mode = e.int_field(cfg, c"uiMode");
            e.drop_local(cfg);
            mode
        })
        .is_some_and(|m| (m & 0x30) == 0x20);
    e.drop_local(res);
    night
}

fn resolve_res_ids(e: Env, ctx: Obj) -> ResIds {
    let Some(res) = e.call(
        ctx,
        c"getResources",
        c"()Landroid/content/res/Resources;",
        &[],
    ) else {
        return EMPTY_RES;
    };
    let out = (|| {
        let pkg = e.call(ctx, c"getPackageName", c"()Ljava/lang/String;", &[])?;
        let kind = e.text("id")?;
        let res_cls = e.class_of(res)?;
        let get_id = e.method_id(
            res_cls,
            c"getIdentifier",
            c"(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
        );
        e.drop_local(res_cls);
        let get_id = match get_id {
            Some(m) => m,
            None => {
                e.drop_local(kind);
                e.drop_local(pkg);
                return None;
            }
        };
        let lookup = |name: &str| -> i32 {
            let Some(n) = e.text(name) else {
                return 0;
            };
            let id = e
                .call_int_id(res, get_id, &[obj(n), obj(kind), obj(pkg)])
                .unwrap_or(0);
            e.drop_local(n);
            id
        };
        let ids = ResIds {
            resolved: true,
            v3t: lookup("v3t"),
            cv1: lookup("cv1"),
            osm: lookup("osm"),
            seek: [
                lookup("video_seek_bar"),
                lookup("video_seek_duration"),
                lookup("video_seek_duration_mask"),
                lookup("video_seek_thum"),
            ],
            vvg: lookup("vvg"),
            widget_container: lookup("widget_container"),
            lqz: lookup("lqz"),
            aqw: lookup("aqw"),
            aqx: lookup("aqx"),
        };
        e.drop_local(kind);
        e.drop_local(pkg);
        Some(ids)
    })()
    .unwrap_or(EMPTY_RES);
    e.drop_local(res);
    out
}

fn view_window_y(e: Env, view: Obj) -> Option<i32> {
    let arr = e.int_array(&[0, 0])?;
    let ok = e
        .void(view, c"getLocationInWindow", c"([I)V", &[obj(arr)])
        .is_some();
    let mut loc = [0i32; 2];
    let read = ok && e.read_int_array(arr, &mut loc);
    e.drop_local(arr);
    read.then_some(loc[1])
}

fn screen_width(e: Env, ctx: Obj, density: f32) -> i32 {
    if let Some(res) = e.call(
        ctx,
        c"getResources",
        c"()Landroid/content/res/Resources;",
        &[],
    ) {
        if let Some(dm) = e.call(
            res,
            c"getDisplayMetrics",
            c"()Landroid/util/DisplayMetrics;",
            &[],
        ) {
            let w = e.int_field(dm, c"widthPixels").unwrap_or(0);
            e.drop_local(dm);
            e.drop_local(res);
            if w > 0 {
                return w;
            }
        } else {
            e.drop_local(res);
        }
    }
    dp(density, 360.0)
}

fn hide_top_bar(e: Env, ids: &ViewIds, top_bar: Obj) {
    // Parent alpha = 0 hides "Đề xuất", its white underline indicator, Live, and Search icons
    // visually while keeping visibility == VISIBLE so Live (left) and Search (right) stay clickable.
    ids.set_alpha(e, top_bar, 0.0);
    if !e.instance_of(top_bar, ids.vg_cls) {
        return;
    }
    let count = ids.child_count(e, top_bar);
    for i in 0..count.min(12) {
        if let Some(child) = ids.child_at(e, top_bar, i) {
            ids.set_alpha(e, child, 0.0);
            e.drop_local(child);
        }
    }
}

fn collect_view_text(e: Env, ids: &ViewIds, view: Obj, depth: u8, out: &mut String) {
    if view.is_null() || depth > 5 {
        return;
    }
    if let Some(cd) = e.call(
        view,
        c"getContentDescription",
        c"()Ljava/lang/CharSequence;",
        &[],
    ) {
        if let Some(o) = e.call(cd, c"toString", c"()Ljava/lang/String;", &[]) {
            if let Some(s) = e.read(o) {
                if !s.is_empty() {
                    out.push(' ');
                    out.push_str(&s);
                }
            }
            e.drop_local(o);
        }
        e.drop_local(cd);
    }
    if ids.tv_cls.is_some_and(|c| e.instance_of(view, c)) {
        if let Some(cs) = e.call(view, c"getText", c"()Ljava/lang/CharSequence;", &[]) {
            if let Some(o) = e.call(cs, c"toString", c"()Ljava/lang/String;", &[]) {
                if let Some(s) = e.read(o) {
                    if !s.is_empty() {
                        out.push(' ');
                        out.push_str(&s);
                    }
                }
                e.drop_local(o);
            }
            e.drop_local(cs);
        }
        return;
    }
    if e.instance_of(view, ids.vg_cls) {
        let count = ids.child_count(e, view);
        for i in 0..count.min(8) {
            if let Some(child) = ids.child_at(e, view, i) {
                collect_view_text(e, ids, child, depth + 1, out);
                e.drop_local(child);
            }
        }
    }
}

fn hide_clutter_pills(e: Env, ids: &ViewIds, container: Obj, depth: u8) {
    if depth > 2 || !e.instance_of(container, ids.vg_cls) {
        return;
    }
    let count = ids.child_count(e, container);
    for i in 0..count.min(8) {
        let Some(child) = ids.child_at(e, container, i) else {
            continue;
        };
        if ids.vis(e, child) == 0 {
            let mut text = String::new();
            collect_view_text(e, ids, child, 0, &mut text);
            if is_profile_clutter_pill(&text) {
                // Only hide leaf pills: if child is a row with non-clutter siblings, descend instead.
                let mut mixed_row = false;
                if depth < 2 && e.instance_of(child, ids.vg_cls) {
                    let n = ids.child_count(e, child);
                    if n >= 2 {
                        for j in 0..n.min(8) {
                            if let Some(sub) = ids.child_at(e, child, j) {
                                if ids.vis(e, sub) == 0 {
                                    let mut sub_txt = String::new();
                                    collect_view_text(e, ids, sub, 0, &mut sub_txt);
                                    let trimmed = sub_txt.trim();
                                    if !trimmed.is_empty() && !is_profile_clutter_pill(trimmed) {
                                        mixed_row = true;
                                    }
                                }
                                e.drop_local(sub);
                                if mixed_row {
                                    break;
                                }
                            }
                        }
                    }
                }
                if mixed_row {
                    hide_clutter_pills(e, ids, child, depth + 1);
                } else {
                    ids.set_vis(e, child, 8);
                }
            } else if depth < 2 && e.instance_of(child, ids.vg_cls) {
                hide_clutter_pills(e, ids, child, depth + 1);
            }
        }
        e.drop_local(child);
    }
}

fn clean_profile_clutter(e: Env, ids: &ViewIds, decor: Obj, res: ResIds) {
    if let Some(banner) = ids.find(e, decor, res.lqz) {
        if ids.vis(e, banner) == 0 {
            let mut text = String::new();
            collect_view_text(e, ids, banner, 0, &mut text);
            if is_expired_story_banner(&text) {
                ids.set_vis(e, banner, 8);
            }
        }
        e.drop_local(banner);
    }
    for cid in [res.aqw, res.aqx] {
        if let Some(container) = ids.find(e, decor, cid) {
            hide_clutter_pills(e, ids, container, 0);
            e.drop_local(container);
        }
    }
}

fn apply_feed_shift_tree(e: Env, ids: &ViewIds, decor: Obj, res: ResIds, shift_y: f32) {
    for id in res.seek {
        if let Some(v) = ids.find(e, decor, id) {
            ids.set_ty(e, v, shift_y);
            e.drop_local(v);
        }
    }
    if res.vvg == 0 || res.widget_container == 0 {
        return;
    }
    let Some(pager_wrap) = ids.find(e, decor, res.vvg) else {
        return;
    };
    let mut stack = vec![(pager_wrap, 0u8)];
    while let Some((node, depth)) = stack.pop() {
        if let Some(w) = ids.find(e, node, res.widget_container) {
            ids.set_ty(e, w, shift_y);
            e.drop_local(w);
        }
        if depth < 2 && e.instance_of(node, ids.vg_cls) {
            let n = ids.child_count(e, node);
            for i in 0..n.min(6) {
                if let Some(c) = ids.child_at(e, node, i) {
                    stack.push((c, depth + 1));
                }
            }
        }
        if depth > 0 {
            e.drop_local(node);
        }
    }
    e.drop_local(pager_wrap);
}

fn apply_clear_mode_tree(e: Env, ids: &ViewIds, decor: Obj, res: ResIds, clear: bool) {
    let alpha = if clear { 0.0 } else { 1.0 };
    for id in res.seek {
        if let Some(v) = ids.find(e, decor, id) {
            ids.set_alpha(e, v, alpha);
            e.drop_local(v);
        }
    }
    if res.vvg == 0 || res.widget_container == 0 {
        return;
    }
    let Some(pager_wrap) = ids.find(e, decor, res.vvg) else {
        return;
    };
    let vis = if clear { 4 } else { 0 };
    let mut stack = vec![(pager_wrap, 0u8)];
    while let Some((node, depth)) = stack.pop() {
        if let Some(w) = ids.find(e, node, res.widget_container) {
            ids.set_vis(e, w, vis);
            e.drop_local(w);
        }
        if depth < 2 && e.instance_of(node, ids.vg_cls) {
            let n = ids.child_count(e, node);
            for i in 0..n.min(6) {
                if let Some(c) = ids.child_at(e, node, i) {
                    stack.push((c, depth + 1));
                }
            }
        }
        if depth > 0 {
            e.drop_local(node);
        }
    }
    e.drop_local(pager_wrap);
}

pub(crate) fn toggle_clear_mode(e: Env) -> bool {
    let work = {
        let Ok(mut s) = DOCK.lock() else {
            return false;
        };
        s.clear_mode = !s.clear_mode;
        let mut collapse = false;
        if s.clear_mode && s.expanded {
            s.expanded = false;
            s.animating = true;
            s.last_tick_ms = 0;
            collapse = true;
        }
        (s.clear_mode, s.decor, s.res, collapse)
    };
    let (on, decor, res, collapse) = work;
    if let Some(decor) = decor {
        let _ = e.frame(16, || {
            let ids = view_ids(e)?;
            apply_clear_mode_tree(e, ids, decor, res, on);
            if collapse {
                schedule_tick(e, decor, ANIM_STEP_MS);
            }
            Some(())
        });
    }
    on
}

pub(crate) fn sync_cell_shift(e: Env, video_view: Obj) {
    if !ui_enabled() || video_view.is_null() {
        return;
    }
    let (widget_id, shift_y, clear_mode) = {
        let Ok(s) = DOCK.lock() else {
            return;
        };
        if s.res.widget_container == 0 {
            return;
        }
        (
            s.res.widget_container,
            compute_feed_shift(s.reveal, s.bar_h_px, current_bottom_lift(), s.density),
            s.clear_mode,
        )
    };
    let _ = e.frame(12, || {
        let ids = view_ids(e)?;
        let get_parent = ids.get_parent?;
        let mut cur = video_view;
        let mut owned = false;
        for _ in 0..4 {
            let Some(parent) = e.call_obj_id(cur, get_parent, &[]) else {
                break;
            };
            if owned {
                e.drop_local(cur);
            }
            if !e.instance_of(parent, ids.view_cls) {
                e.drop_local(parent);
                owned = false;
                break;
            }
            cur = parent;
            owned = true;
            if let Some(w) = ids.find(e, cur, widget_id) {
                ids.set_ty(e, w, shift_y);
                if clear_mode {
                    ids.set_vis(e, w, 4);
                }
                e.drop_local(w);
                break;
            }
        }
        if owned {
            e.drop_local(cur);
        }
        Some(())
    });
}

fn sync_chrome(e: Env, decor: Obj) {
    let _ = e.frame(32, || {
        let ids = view_ids(e)?;
        let ctx = e.call(decor, c"getContext", c"()Landroid/content/Context;", &[])?;
        let mut res = DOCK.lock().map(|s| s.res).unwrap_or(EMPTY_RES);
        if !res.resolved {
            res = resolve_res_ids(e, ctx);
            if let Ok(mut s) = DOCK.lock() {
                s.res = res;
            }
        }

        // 1. Top bar (#v3t): hide "Đề xuất", underline bar, Live & Search icons visually while keeping icons clickable.
        if let Some(top_bar) = ids.find(e, decor, res.v3t) {
            hide_top_bar(e, ids, top_bar);
            e.drop_local(top_bar);
        }
        let night_mode = is_night_mode(e, ctx);
        let glass_style = current_glass_style();
        let bottom_lift = current_bottom_lift();

        // 2. Hide stock bottom bar divider (cv1) and stock tab bar (osm) visually while capturing its 4 real tabs.
        if let Some(div) = ids.find(e, decor, res.cv1) {
            ids.set_vis(e, div, 8);
            e.drop_local(div);
        }
        let Some(bar) = ids.find(e, decor, res.osm) else {
            return Some(());
        };

        let stock_visible = ids
            .is_shown
            .and_then(|m| e.call_bool_id(bar, m, &[]))
            .unwrap_or(false)
            && ids.vis(e, bar) == 0;
        ids.set_alpha(e, bar, 0.0);

        let (same_bar, cached_tabs) = DOCK
            .lock()
            .map(|s| {
                let same = s.stock_bar.is_some_and(|old| e.same_object(old, bar))
                    && s.stock_tabs.iter().all(Option::is_some);
                (same, s.stock_tabs)
            })
            .unwrap_or((false, [None; TAB_COUNT]));

        let mut mapped: [Option<Obj>; TAB_COUNT] = [None; TAB_COUNT];
        let mut selected_slot = None;

        if same_bar {
            for (idx, item) in cached_tabs.iter().enumerate() {
                if let Some(v) = *item {
                    if ids.vis(e, v) == 0 {
                        ids.set_vis(e, v, 4);
                    }
                    if selected_slot.is_none()
                        && ids
                            .is_selected
                            .and_then(|m| e.call_bool_id(v, m, &[]))
                            .unwrap_or(false)
                    {
                        selected_slot = Some(idx);
                    }
                }
            }
        } else {
            e.void(
                bar,
                c"setBackground",
                c"(Landroid/graphics/drawable/Drawable;)V",
                &[obj(null_mut())],
            );
            // Collect non-GONE children of #osm and map them to the 4 dock slots.
            let count = ids.child_count(e, bar);
            let mut leftover = Vec::new();
            for i in 0..count.min(8) {
                let Some(child) = ids.child_at(e, bar, i) else {
                    continue;
                };
                if ids.vis(e, child) == 8 {
                    e.drop_local(child);
                    continue;
                }
                // Make stock tabs INVISIBLE so edge taps never hit them while performClick() still works.
                ids.set_vis(e, child, 4);
                let mut desc = String::new();
                collect_view_text(e, ids, child, 0, &mut desc);
                if let Some(slot) = match_stock_tab_slot(&desc) {
                    if mapped[slot].is_none() {
                        mapped[slot] = Some(child);
                        continue;
                    }
                }
                leftover.push(child);
            }
            for child in leftover {
                if let Some(slot) = mapped.iter_mut().find(|s| s.is_none()) {
                    *slot = Some(child);
                } else {
                    e.drop_local(child);
                }
            }
            for (idx, item) in mapped.iter().enumerate() {
                if let Some(v) = *item {
                    if ids
                        .is_selected
                        .and_then(|m| e.call_bool_id(v, m, &[]))
                        .unwrap_or(false)
                    {
                        selected_slot = Some(idx);
                        break;
                    }
                }
            }
        }

        let bar_h = e.int(bar, c"getHeight", c"()I", &[]).unwrap_or(0);
        let decor_h = e.int(decor, c"getHeight", c"()I", &[]).unwrap_or(0);
        let bar_y = if stock_visible && bar_h > 0 && decor_h > bar_h {
            view_window_y(e, bar).filter(|&y| y > decor_h / 2 && y + bar_h <= decor_h + 4)
        } else {
            None
        };

        struct SyncVisual {
            dock: Obj,
            drop: Obj,
            toggle: Option<Obj>,
            tabs: [Option<Obj>; TAB_COUNT],
            active: usize,
            left_margin: i32,
            dock_w: i32,
            dock_h: i32,
            toggle_w: i32,
            right_margin: i32,
            margin: i32,
            pad: i32,
            density: f32,
            light: bool,
            glass_style: u8,
            relayout: bool,
            restyle_tabs: bool,
        }
        let mut visual: Option<SyncVisual> = None;
        let mut feed_shift = None;
        let mut clear_sync: Option<bool> = None;
        let mut active_tab = 0usize;

        if let Ok(mut s) = DOCK.lock() {
            s.night_mode = night_mode;
            s.stock_visible = stock_visible;
            s.bottom_lift = bottom_lift;
            if bar_h > 0 {
                s.bar_h_px = bar_h;
            }
            if stock_visible {
                feed_shift = Some(compute_feed_shift(
                    s.reveal,
                    s.bar_h_px,
                    bottom_lift,
                    s.density,
                ));
            }
            if !same_bar {
                if let Some(old) = s.stock_bar.replace(e.global(bar).unwrap_or(null_mut())) {
                    if !old.is_null() {
                        e.drop_global(old);
                    }
                }
                if s.stock_bar.is_some_and(Obj::is_null) {
                    s.stock_bar = None;
                }
                for (i, local) in mapped.into_iter().enumerate() {
                    if let Some(local) = local {
                        let g = e.global(local);
                        e.drop_local(local);
                        if let Some(old) = std::mem::replace(&mut s.stock_tabs[i], g) {
                            e.drop_global(old);
                        }
                    }
                }
            }
            let mut tab_changed = false;
            if let Some(sel) = selected_slot {
                if !s.droplet.dragging && s.droplet.active != sel {
                    s.droplet.snap_to(sel);
                    s.animating = true;
                    tab_changed = true;
                }
            }
            active_tab = s.droplet.active;
            if s.clear_mode && active_tab != 0 {
                s.clear_mode = false;
                clear_sync = Some(false);
            } else if s.clear_mode && stock_visible {
                clear_sync = Some(true);
            }
            let want_light = s.droplet.active != 0 && !s.night_mode;
            let theme_changed = want_light != s.light_mode || glass_style != s.glass_style;
            s.light_mode = want_light;
            s.glass_style = glass_style;

            let mut need_relayout = false;
            if let Some(by) = bar_y {
                let (new_h, new_margin) = compute_dock_bounds(decor_h, by, bar_h, s.density);
                if new_h != s.dock_h_px || new_margin != s.bottom_margin_px {
                    s.dock_h_px = new_h;
                    s.bottom_margin_px = new_margin;
                    need_relayout = true;
                }
            }
            if need_relayout || theme_changed || tab_changed {
                if let (Some(dock), Some(drop)) = (s.dock, s.drop) {
                    visual = Some(SyncVisual {
                        dock,
                        drop,
                        toggle: s.toggle,
                        tabs: s.tabs,
                        active: s.droplet.active,
                        left_margin: s.left_margin_px,
                        dock_w: s.dock_w_px as i32,
                        dock_h: s.dock_h_px,
                        toggle_w: s.toggle_w_px,
                        right_margin: s.right_margin_px,
                        margin: s.bottom_margin_px,
                        pad: s.pad_px as i32,
                        density: s.density,
                        light: s.light_mode,
                        glass_style: s.glass_style,
                        relayout: need_relayout,
                        restyle_tabs: theme_changed || tab_changed,
                    });
                }
            }
            if let Some(toggle) = s.toggle {
                ids.set_vis(e, toggle, if stock_visible { 0 } else { 8 });
            }
            if let Some(dock) = s.dock {
                let vis = if stock_visible && (s.expanded || s.reveal > 0.001) {
                    0
                } else {
                    8
                };
                ids.set_vis(e, dock, vis);
            }
        } else {
            for local in mapped.into_iter().flatten() {
                e.drop_local(local);
            }
        }
        if let Some(v) = visual {
            if v.relayout {
                let slot_w = ((v.dock_w - v.pad * 2) / TAB_COUNT as i32).max(1);
                let drop_h = (v.dock_h - v.pad * 2).max(1);
                if let Some(dock_lp) = e.construct(
                    c"android/widget/FrameLayout$LayoutParams",
                    c"(III)V",
                    &[int(v.dock_w), int(v.dock_h), int(GRAVITY_BOTTOM_LEFT)],
                ) {
                    e.void(
                        dock_lp,
                        c"setMargins",
                        c"(IIII)V",
                        &[int(v.left_margin), int(0), int(0), int(v.margin)],
                    );
                    e.void(
                        v.dock,
                        c"setLayoutParams",
                        c"(Landroid/view/ViewGroup$LayoutParams;)V",
                        &[obj(dock_lp)],
                    );
                    e.drop_local(dock_lp);
                }
                if let Some(drop_lp) = e.construct(
                    c"android/widget/FrameLayout$LayoutParams",
                    c"(III)V",
                    &[int(slot_w), int(drop_h), int(GRAVITY_LEFT_CENTER_V)],
                ) {
                    e.void(
                        v.drop,
                        c"setLayoutParams",
                        c"(Landroid/view/ViewGroup$LayoutParams;)V",
                        &[obj(drop_lp)],
                    );
                    e.drop_local(drop_lp);
                }
                if let Some(toggle) = v.toggle {
                    let toggle_h = dp(v.density, 38.0);
                    if let Some(t_lp) = e.construct(
                        c"android/widget/FrameLayout$LayoutParams",
                        c"(III)V",
                        &[int(v.toggle_w), int(toggle_h), int(GRAVITY_BOTTOM_RIGHT)],
                    ) {
                        e.void(
                            t_lp,
                            c"setMargins",
                            c"(IIII)V",
                            &[int(0), int(0), int(v.right_margin), int(v.margin)],
                        );
                        e.void(
                            toggle,
                            c"setLayoutParams",
                            c"(Landroid/view/ViewGroup$LayoutParams;)V",
                            &[obj(t_lp)],
                        );
                        e.drop_local(t_lp);
                    }
                }
            }
            let p = palette(v.light, v.glass_style);
            apply_glass_theme(e, v.dock, v.drop, v.dock_h, v.pad, v.density, p);
            if v.restyle_tabs {
                update_tab_styles(e, &v.tabs, v.active, p);
            }
        }
        if let Some(shift_y) = feed_shift {
            apply_feed_shift_tree(e, ids, decor, res, shift_y);
        }
        if let Some(clear) = clear_sync {
            apply_clear_mode_tree(e, ids, decor, res, clear);
        }
        if stock_visible && active_tab == 3 {
            clean_profile_clutter(e, ids, decor, res);
        }
        e.drop_local(bar);
        Some(())
    });
}

fn update_tab_styles(e: Env, tabs: &[Option<Obj>; TAB_COUNT], active: usize, p: &GlassPalette) {
    let shadow_r = if p.shadow != 0 { 3.0f32 } else { 0.0f32 };
    let shadow_dy = if p.shadow != 0 { 1.0f32 } else { 0.0f32 };
    for (i, tab) in tabs.iter().enumerate() {
        let Some(v) = *tab else { continue };
        let on = i == active;
        e.void(
            v,
            c"setTextColor",
            c"(I)V",
            &[int(if on { p.tab_active } else { p.tab_idle })],
        );
        e.void(
            v,
            c"setTypeface",
            c"(Landroid/graphics/Typeface;I)V",
            &[obj(null_mut()), int(if on { 1 } else { 0 })],
        );
        e.void(
            v,
            c"setShadowLayer",
            c"(FFFI)V",
            &[float(shadow_r), float(0.0), float(shadow_dy), int(p.shadow)],
        );
        let scale = if on { 1.0 } else { 0.96 };
        e.void(v, c"setScaleX", c"(F)V", &[float(scale)]);
        e.void(v, c"setScaleY", c"(F)V", &[float(scale)]);
    }
}

fn apply_droplet_transform(e: Env, drop: Obj, x: f32, sx: f32, sy: f32, dock_w: f32, pad: f32) {
    let slot_w = (dock_w - 2.0 * pad).max(1.0) / TAB_COUNT as f32;
    let tx = x * slot_w;
    if let Some(ids) = view_ids(e) {
        ids.set_tx(e, drop, tx);
        ids.set_sx(e, drop, sx);
        ids.set_sy(e, drop, sy);
    } else {
        e.void(drop, c"setTranslationX", c"(F)V", &[float(tx)]);
        e.void(drop, c"setScaleX", c"(F)V", &[float(sx)]);
        e.void(drop, c"setScaleY", c"(F)V", &[float(sy)]);
    }
}

fn apply_dock_reveal(e: Env, dock: Obj, reveal: f32, density: f32, stock_visible: bool) {
    let Some(ids) = view_ids(e) else {
        return;
    };
    if !stock_visible || reveal <= 0.001 {
        ids.set_vis(e, dock, 8);
        return;
    }
    ids.set_vis(e, dock, 0);
    ids.set_alpha(e, dock, reveal);
    let slide = (1.0 - reveal) * dp(density, 34.0) as f32;
    let scale = 0.90 + 0.10 * reveal;
    ids.set_tx(e, dock, slide);
    ids.set_sx(e, dock, scale);
    ids.set_sy(e, dock, scale);
}

fn schedule_tick(e: Env, view: Obj, delay_ms: i64) {
    let Some(r) = shared_runnable(e) else {
        return;
    };
    if let Some(m) = view_ids(e).and_then(|ids| ids.post_delayed) {
        let _ = e.call_bool_id(view, m, &[obj(r), long(delay_ms)]);
    } else {
        let _ = e.bool(
            view,
            c"postDelayed",
            c"(Ljava/lang/Runnable;J)Z",
            &[obj(r), long(delay_ms)],
        );
    }
}

fn create_dock(e: Env, activity: Obj, decor: Obj) -> Option<()> {
    let density = e.density(activity).unwrap_or(2.5);
    let sw = screen_width(e, activity, density);
    let (left_margin, dock_w, toggle_w, right_margin) = compute_dock_layout(sw, density);
    let dock_h = dp(density, 40.0);
    let pad = dp(density, 3.5);
    let slot_w = ((dock_w - pad * 2) / TAB_COUNT as i32).max(1);
    let drop_h = dock_h - pad * 2;
    let bottom_margin = dp(density, 18.0);
    let night_mode = is_night_mode(e, activity);
    let glass_style = current_glass_style();
    let bottom_lift = current_bottom_lift();
    let res = resolve_res_ids(e, activity);
    let init_palette = palette(false, glass_style);

    let dock = e.construct(
        c"android/widget/FrameLayout",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(dock, c"setId", c"(I)V", &[int(DOCK_ROOT_ID)]);
    e.void(
        dock,
        c"setPadding",
        c"(IIII)V",
        &[int(pad), int(pad), int(pad), int(pad)],
    );
    e.void(dock, c"setClickable", c"(Z)V", &[boolean(true)]);
    // Start collapsed so full-screen video is completely unobstructed until corner toggle is tapped.
    e.void(dock, c"setVisibility", c"(I)V", &[int(8)]);
    e.void(dock, c"setAlpha", c"(F)V", &[float(0.0)]);

    // Liquid glass water-drop lens indicator behind tab labels.
    let drop = e.construct(
        c"android/view/View",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(drop, c"setId", c"(I)V", &[int(DOCK_DROP_ID)]);
    apply_glass_theme(e, dock, drop, dock_h, pad, density, init_palette);
    let drop_lp = e.construct(
        c"android/widget/FrameLayout$LayoutParams",
        c"(III)V",
        &[int(slot_w), int(drop_h), int(GRAVITY_LEFT_CENTER_V)],
    )?;
    e.void(
        dock,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(drop), obj(drop_lp)],
    )?;

    // 4-tab horizontal row (labels sit above the water-drop lens; touches are handled by the capsule).
    let row = e.construct(
        c"android/widget/LinearLayout",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(row, c"setOrientation", c"(I)V", &[int(0)]);
    let tab_pad_x = dp(density, 2.0);
    let mut tab_globals: [Option<Obj>; TAB_COUNT] = [None; TAB_COUNT];
    for (i, label) in TAB_LABELS.iter().enumerate() {
        let tv = e.construct(
            c"android/widget/TextView",
            c"(Landroid/content/Context;)V",
            &[obj(activity)],
        )?;
        e.void(tv, c"setId", c"(I)V", &[int(DOCK_TAB_BASE + i as i32)]);
        e.void(
            tv,
            c"setText",
            c"(Ljava/lang/CharSequence;)V",
            &[e.string(label)?],
        );
        e.void(tv, c"setSingleLine", c"(Z)V", &[boolean(true)]);
        e.void(tv, c"setTextSize", c"(F)V", &[float(10.5)]);
        e.void(tv, c"setGravity", c"(I)V", &[int(GRAVITY_CENTER)]);
        e.void(
            tv,
            c"setPadding",
            c"(IIII)V",
            &[int(tab_pad_x), int(0), int(tab_pad_x), int(0)],
        );
        let lp = e.construct(
            c"android/widget/LinearLayout$LayoutParams",
            c"(IIF)V",
            &[int(0), int(-1), float(1.0)],
        )?;
        e.void(
            row,
            c"addView",
            c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
            &[obj(tv), obj(lp)],
        )?;
        tab_globals[i] = e.global(tv);
    }
    let row_lp = e.construct(
        c"android/widget/FrameLayout$LayoutParams",
        c"(II)V",
        &[int(-1), int(-1)],
    )?;
    e.void(
        dock,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(row), obj(row_lp)],
    )?;

    let listener = e.construct(c"rust/H", c"()V", &[])?;
    e.void(
        dock,
        c"setOnTouchListener",
        c"(Landroid/view/View$OnTouchListener;)V",
        &[obj(listener)],
    )?;

    let dock_lp = e.construct(
        c"android/widget/FrameLayout$LayoutParams",
        c"(III)V",
        &[int(dock_w), int(dock_h), int(GRAVITY_BOTTOM_LEFT)],
    )?;
    e.void(
        dock_lp,
        c"setMargins",
        c"(IIII)V",
        &[int(left_margin), int(0), int(0), int(bottom_margin)],
    );
    e.void(
        decor,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(dock), obj(dock_lp)],
    )?;

    // Invisible bottom-right corner toggle button (alpha = 0, always reachable on the 4 main tabs).
    let toggle = e.construct(
        c"android/view/View",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(toggle, c"setId", c"(I)V", &[int(DOCK_TOGGLE_ID)]);
    e.void(toggle, c"setAlpha", c"(F)V", &[float(0.0)]);
    e.void(toggle, c"setClickable", c"(Z)V", &[boolean(true)]);
    e.void(
        toggle,
        c"setOnTouchListener",
        c"(Landroid/view/View$OnTouchListener;)V",
        &[obj(listener)],
    )?;
    let toggle_h = dp(density, 38.0);
    let toggle_lp = e.construct(
        c"android/widget/FrameLayout$LayoutParams",
        c"(III)V",
        &[int(toggle_w), int(toggle_h), int(GRAVITY_BOTTOM_RIGHT)],
    )?;
    e.void(
        toggle_lp,
        c"setMargins",
        c"(IIII)V",
        &[int(0), int(0), int(right_margin), int(bottom_margin)],
    );
    e.void(
        decor,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(toggle), obj(toggle_lp)],
    )?;

    update_tab_styles(e, &tab_globals, 0, init_palette);
    if let Ok(mut s) = DOCK.lock() {
        drop_refs(e, &mut s);
        s.decor = e.global(decor);
        s.dock = e.global(dock);
        s.drop = e.global(drop);
        s.toggle = e.global(toggle);
        s.tabs = tab_globals;
        s.density = density;
        s.pad_px = pad as f32;
        s.left_margin_px = left_margin;
        s.dock_w_px = dock_w as f32;
        s.dock_h_px = dock_h;
        s.toggle_w_px = toggle_w;
        s.right_margin_px = right_margin;
        s.bottom_margin_px = bottom_margin;
        s.res = res;
        s.stock_visible = true;
        s.expanded = false;
        s.reveal = 0.0;
        s.night_mode = night_mode;
        s.light_mode = false;
        s.glass_style = glass_style;
        s.bottom_lift = bottom_lift;
        s.clear_mode = false;
        s.droplet = DropletState::default();
        s.animating = false;
        s.last_tick_ms = 0;
        s.next_sync_ms = 0;
    } else {
        for g in tab_globals.into_iter().flatten() {
            e.drop_global(g);
        }
    }
    Some(())
}

pub(crate) fn attach(e: Env, activity: Obj, decor: Obj) {
    if !ui_enabled() || activity.is_null() || decor.is_null() {
        return;
    }
    let _ = e.frame(32, || {
        let existing = e.call(
            decor,
            c"findViewById",
            c"(I)Landroid/view/View;",
            &[int(DOCK_ROOT_ID)],
        );
        if existing.is_none() {
            create_dock(e, activity, decor)?;
        }
        sync_chrome(e, decor);
        schedule_tick(e, decor, 180);
        Some(())
    });
}

pub(crate) fn tick(e: Env, now: i64) {
    if !ui_enabled() {
        return;
    }
    struct AnimFrame {
        dock: Option<Obj>,
        drop: Option<Obj>,
        x: f32,
        sx: f32,
        sy: f32,
        dock_w: f32,
        pad: f32,
        reveal: f32,
        shift_y: f32,
        res: ResIds,
        density: f32,
        stock_visible: bool,
        running: bool,
    }
    let work = {
        let Ok(mut s) = DOCK.lock() else {
            return;
        };
        let Some(decor) = s.decor else {
            return;
        };
        let do_sync = now >= s.next_sync_ms;
        if do_sync {
            s.next_sync_ms = now + CHROME_SYNC_MS;
        }
        let anim = if s.animating {
            let dt = if s.last_tick_ms > 0 {
                (now - s.last_tick_ms) as f32 / 1000.0
            } else {
                0.016
            };
            s.last_tick_ms = now;
            let (sx, sy, drop_run) = s.droplet.step(dt);
            let (next_rev, rev_run) = step_reveal(s.reveal, s.expanded, dt);
            s.reveal = next_rev;
            let running = drop_run || rev_run;
            s.animating = running;
            if !running {
                s.last_tick_ms = 0;
            }
            Some(AnimFrame {
                dock: s.dock,
                drop: s.drop,
                x: s.droplet.x,
                sx,
                sy,
                dock_w: s.dock_w_px,
                pad: s.pad_px,
                reveal: s.reveal,
                shift_y: compute_feed_shift(s.reveal, s.bar_h_px, current_bottom_lift(), s.density),
                res: s.res,
                density: s.density,
                stock_visible: s.stock_visible,
                running,
            })
        } else {
            None
        };
        (decor, do_sync, anim)
    };

    let (decor, do_sync, anim) = work;
    let Some(ids) = view_ids(e) else {
        return;
    };
    let attached = ids
        .is_attached
        .and_then(|m| e.call_bool_id(decor, m, &[]))
        .unwrap_or(false);
    if !attached {
        if let Ok(mut s) = DOCK.lock() {
            s.animating = false;
        }
        return;
    }
    if let Some(f) = anim {
        if let Some(dock) = f.dock {
            apply_dock_reveal(e, dock, f.reveal, f.density, f.stock_visible);
        }
        if let Some(drop) = f.drop {
            apply_droplet_transform(e, drop, f.x, f.sx, f.sy, f.dock_w, f.pad);
        }
        if f.stock_visible {
            apply_feed_shift_tree(e, ids, decor, f.res, f.shift_y);
        }
        if f.running {
            schedule_tick(e, decor, ANIM_STEP_MS);
        }
    }
    if do_sync {
        let focused = ids
            .has_focus
            .and_then(|m| e.call_bool_id(decor, m, &[]))
            .unwrap_or(false);
        if focused {
            sync_chrome(e, decor);
            schedule_tick(e, decor, CHROME_SYNC_MS);
        }
    }
}

#[no_mangle]
extern "system" fn Java_rust_H_onTouch(e: Env, _: Obj, view: Obj, event: Obj) -> bool {
    if view.is_null() || event.is_null() {
        return false;
    }
    let mut handled = false;
    let _ = e.frame(16, || {
        let id = e.int(view, c"getId", c"()I", &[])?;
        let action = e.int(event, c"getActionMasked", c"()I", &[])?;
        if id == DOCK_TOGGLE_ID {
            handled = true;
            if action == ACTION_DOWN {
                if let Some(parent) =
                    e.call(view, c"getParent", c"()Landroid/view/ViewParent;", &[])
                {
                    e.void(
                        parent,
                        c"requestDisallowInterceptTouchEvent",
                        c"(Z)V",
                        &[boolean(true)],
                    );
                    e.drop_local(parent);
                }
            } else if action == ACTION_UP {
                let state = {
                    let Ok(mut s) = DOCK.lock() else {
                        return Some(());
                    };
                    s.expanded = !s.expanded;
                    s.animating = true;
                    s.last_tick_ms = 0;
                    if s.expanded && s.reveal < 0.05 {
                        s.reveal = 0.05;
                    }
                    (s.decor, s.dock, s.reveal, s.density, s.stock_visible)
                };
                let (decor, dock, reveal, density, stock_visible) = state;
                e.bool(
                    view,
                    c"performHapticFeedback",
                    c"(I)Z",
                    &[int(HAPTIC_KEYBOARD_TAP)],
                );
                if let Some(dock) = dock {
                    apply_dock_reveal(e, dock, reveal, density, stock_visible);
                }
                if let Some(decor) = decor {
                    schedule_tick(e, decor, ANIM_STEP_MS);
                }
            }
            return Some(());
        }
        if id != DOCK_ROOT_ID {
            return Some(());
        }
        handled = true;
        if action == ACTION_DOWN {
            if let Some(parent) = e.call(view, c"getParent", c"()Landroid/view/ViewParent;", &[]) {
                e.void(
                    parent,
                    c"requestDisallowInterceptTouchEvent",
                    c"(Z)V",
                    &[boolean(true)],
                );
                e.drop_local(parent);
            }
        }
        let x = e.float(event, c"getX", c"()F", &[])?;
        let w = e.int(view, c"getWidth", c"()I", &[]).unwrap_or(0) as f32;

        let (decor, dock, drop, tabs, style_slot, click_target, start_anim, snap, retheme) = {
            let Ok(mut s) = DOCK.lock() else {
                return Some(());
            };
            if w > 10.0 {
                s.dock_w_px = w;
            }
            let dock_w = s.dock_w_px;
            let pad = s.pad_px;
            let mut style_slot = None;
            let mut click_target = None;
            let mut start_anim = false;
            let mut retheme = false;
            match action {
                ACTION_DOWN => {
                    s.droplet.on_down(x, dock_w, pad);
                    style_slot = Some(s.droplet.hovered);
                    s.animating = true;
                    start_anim = true;
                }
                ACTION_MOVE => {
                    if s.droplet.on_move(x, dock_w, pad) {
                        style_slot = Some(s.droplet.hovered);
                    }
                    if !s.animating {
                        s.animating = true;
                        start_anim = true;
                    }
                }
                ACTION_UP | ACTION_CANCEL => {
                    let commit = action == ACTION_UP;
                    let committed = s.droplet.on_up(x, dock_w, pad, commit);
                    style_slot = Some(s.droplet.active);
                    click_target = committed.and_then(|idx| s.stock_tabs[idx]);
                    if committed.is_some() && RUNTIME.get().is_some_and(Runtime::auto_hide_dock) {
                        s.expanded = false;
                        s.last_tick_ms = 0;
                    }
                    let want_light = s.droplet.active != 0 && !s.night_mode;
                    let style = current_glass_style();
                    if want_light != s.light_mode || style != s.glass_style {
                        s.light_mode = want_light;
                        s.glass_style = style;
                        retheme = true;
                    }
                    s.animating = true;
                    start_anim = true;
                }
                _ => {}
            }
            (
                s.decor,
                s.dock,
                s.drop,
                s.tabs,
                style_slot,
                click_target,
                start_anim,
                (s.droplet.x, dock_w, pad),
                (retheme, s.dock_h_px, s.density, s.light_mode, s.glass_style),
            )
        };

        let (do_retheme, dock_h, density, light, glass_style) = retheme;
        let p = palette(light, glass_style);
        if do_retheme {
            if let (Some(dock), Some(drop)) = (dock, drop) {
                apply_glass_theme(e, dock, drop, dock_h, snap.2 as i32, density, p);
            }
        }
        if let Some(slot) = style_slot {
            update_tab_styles(e, &tabs, slot, p);
        }
        if let Some(target) = click_target {
            e.bool(target, c"performClick", c"()Z", &[]);
            if let Some(decor) = decor {
                schedule_tick(e, decor, 120);
            }
        }
        if let Some(drop) = drop {
            let (dx, dock_w, pad) = snap;
            if action == ACTION_DOWN {
                apply_droplet_transform(e, drop, dx, 1.07, 1.06, dock_w, pad);
            }
        }
        if start_anim {
            if let Some(decor) = decor {
                schedule_tick(e, decor, ANIM_STEP_MS);
            }
        }
        Some(())
    });
    handled
}
