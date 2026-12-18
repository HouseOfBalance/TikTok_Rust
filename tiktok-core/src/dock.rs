#![allow(non_snake_case)]
use crate::{jni::*, preferences::RUNTIME, settings::dp};
use std::ptr::null_mut;
use std::sync::Mutex;

pub(crate) const TAB_COUNT: usize = 4;
const TAB_LABELS: [&str; TAB_COUNT] = ["Trang chủ", "Cửa hàng", "Hộp thư", "Hồ sơ"];

const DOCK_ROOT_ID: i32 = 0x009e10;
const DOCK_DROP_ID: i32 = 0x009e11;
const DOCK_TAB_BASE: i32 = 0x009e20;

const GRAVITY_BOTTOM_CENTER: i32 = 81; // Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL
const GRAVITY_CENTER: i32 = 17;
const GRAVITY_LEFT_CENTER_V: i32 = 19; // Gravity.LEFT | Gravity.CENTER_VERTICAL
const ACTION_DOWN: i32 = 0;
const ACTION_UP: i32 = 1;
const ACTION_MOVE: i32 = 2;
const ACTION_CANCEL: i32 = 3;

const ANIM_STEP_MS: i64 = 16;
const CHROME_SYNC_MS: i64 = 450;

// Liquid Glass palette (frosted dark capsule + luminous specular rim + water-drop lens).
const GLASS_TOP: i32 = 0xC41C212E_u32 as i32;
const GLASS_BOT: i32 = 0xD80D1018_u32 as i32;
const GLASS_RIM: i32 = 0x58FFFFFF_u32 as i32;
const DROP_TOP: i32 = 0x52FFFFFF_u32 as i32;
const DROP_BOT: i32 = 0x26CBD5E1_u32 as i32;
const DROP_RIM: i32 = 0x99FFFFFF_u32 as i32;
const TAB_ACTIVE: i32 = 0xFFFFFFFF_u32 as i32;
const TAB_IDLE: i32 = 0xA8CBD5E1_u32 as i32;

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

struct DockState {
    decor: Option<Obj>,
    dock: Option<Obj>,
    drop: Option<Obj>,
    tabs: [Option<Obj>; TAB_COUNT],
    stock_bar: Option<Obj>,
    stock_tabs: [Option<Obj>; TAB_COUNT],
    density: f32,
    pad_px: f32,
    dock_w_px: f32,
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
    tabs: [None; TAB_COUNT],
    stock_bar: None,
    stock_tabs: [None; TAB_COUNT],
    density: 2.5,
    pad_px: 12.0,
    dock_w_px: 900.0,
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

fn drop_refs(e: Env, s: &mut DockState) {
    for r in [
        s.decor.take(),
        s.dock.take(),
        s.drop.take(),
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

fn set_gradient_bg(
    e: Env,
    view: Obj,
    top: i32,
    bottom: i32,
    stroke: i32,
    radius: f32,
    stroke_w: i32,
) {
    let Some(colors) = e.int_array(&[top, bottom]) else {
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

fn res_id(e: Env, ctx: Obj, name: &str, kind: &str, pkg: &str) -> i32 {
    let Some(res) = e.call(
        ctx,
        c"getResources",
        c"()Landroid/content/res/Resources;",
        &[],
    ) else {
        return 0;
    };
    let id = (|| {
        e.int(
            res,
            c"getIdentifier",
            c"(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[e.string(name)?, e.string(kind)?, e.string(pkg)?],
        )
    })()
    .unwrap_or(0);
    e.drop_local(res);
    id
}

fn nav_bar_height(e: Env, ctx: Obj, density: f32) -> i32 {
    let id = res_id(e, ctx, "navigation_bar_height", "dimen", "android");
    if id != 0 {
        if let Some(res) = e.call(
            ctx,
            c"getResources",
            c"()Landroid/content/res/Resources;",
            &[],
        ) {
            let px = e
                .int(res, c"getDimensionPixelSize", c"(I)I", &[int(id)])
                .unwrap_or(0);
            e.drop_local(res);
            if px > 0 {
                return px.clamp(dp(density, 12.0), dp(density, 52.0));
            }
        }
    }
    dp(density, 20.0)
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

fn find_by_res_name(e: Env, root: Obj, ctx: Obj, pkg: &str, name: &str) -> Option<Obj> {
    let id = res_id(e, ctx, name, "id", pkg);
    if id == 0 {
        return None;
    }
    e.call(root, c"findViewById", c"(I)Landroid/view/View;", &[int(id)])
}

fn hide_text_recursive(e: Env, view: Obj, depth: u8) {
    if view.is_null() || depth > 8 {
        return;
    }
    if let Some(tv_cls) = e.class(c"android/widget/TextView") {
        let is_tv = e.instance_of(view, tv_cls);
        e.drop_local(tv_cls);
        if is_tv {
            e.void(view, c"setAlpha", c"(F)V", &[float(0.0)]);
            return;
        }
    }
    if let Some(vg_cls) = e.class(c"android/view/ViewGroup") {
        let is_vg = e.instance_of(view, vg_cls);
        e.drop_local(vg_cls);
        if !is_vg {
            return;
        }
        let count = e.int(view, c"getChildCount", c"()I", &[]).unwrap_or(0);
        for i in 0..count.min(12) {
            if let Some(child) = e.call(view, c"getChildAt", c"(I)Landroid/view/View;", &[int(i)]) {
                hide_text_recursive(e, child, depth + 1);
                e.drop_local(child);
            }
        }
    }
}

fn collect_view_text(e: Env, view: Obj, depth: u8, out: &mut String) {
    if view.is_null() || depth > 5 {
        return;
    }
    if let Some(cd) = e.call(
        view,
        c"getContentDescription",
        c"()Ljava/lang/CharSequence;",
        &[],
    ) {
        if let Some(s) = e
            .call(cd, c"toString", c"()Ljava/lang/String;", &[])
            .and_then(|o| e.read(o))
        {
            if !s.is_empty() {
                out.push(' ');
                out.push_str(&s);
            }
        }
        e.drop_local(cd);
    }
    if let Some(tv_cls) = e.class(c"android/widget/TextView") {
        let is_tv = e.instance_of(view, tv_cls);
        e.drop_local(tv_cls);
        if is_tv {
            if let Some(cs) = e.call(view, c"getText", c"()Ljava/lang/CharSequence;", &[]) {
                if let Some(s) = e
                    .call(cs, c"toString", c"()Ljava/lang/String;", &[])
                    .and_then(|o| e.read(o))
                {
                    if !s.is_empty() {
                        out.push(' ');
                        out.push_str(&s);
                    }
                }
                e.drop_local(cs);
            }
            return;
        }
    }
    if let Some(vg_cls) = e.class(c"android/view/ViewGroup") {
        let is_vg = e.instance_of(view, vg_cls);
        e.drop_local(vg_cls);
        if !is_vg {
            return;
        }
        let count = e.int(view, c"getChildCount", c"()I", &[]).unwrap_or(0);
        for i in 0..count.min(8) {
            if let Some(child) = e.call(view, c"getChildAt", c"(I)Landroid/view/View;", &[int(i)]) {
                collect_view_text(e, child, depth + 1, out);
                e.drop_local(child);
            }
        }
    }
}

fn sync_chrome(e: Env, decor: Obj) {
    let _ = e.frame(32, || {
        let ctx = e.call(decor, c"getContext", c"()Landroid/content/Context;", &[])?;
        let pkg = e
            .call(ctx, c"getPackageName", c"()Ljava/lang/String;", &[])
            .and_then(|s| e.read(s))?;

        // 1. Top bar: hide "Đề xuất" label while keeping it active; make Live (kf4) & Search (kf7) invisible but clickable.
        if let Some(top_bar) = find_by_res_name(e, decor, ctx, &pkg, "v3t") {
            hide_text_recursive(e, top_bar, 0);
            e.drop_local(top_bar);
        }
        for icon_id in ["kf4", "kf7"] {
            if let Some(icon) = find_by_res_name(e, decor, ctx, &pkg, icon_id) {
                e.void(icon, c"setAlpha", c"(F)V", &[float(0.0)]);
                e.drop_local(icon);
            }
        }

        // 2. Hide stock bottom bar divider (cv1) and stock tab bar (osm) visually while capturing its 4 real tabs.
        if let Some(div) = find_by_res_name(e, decor, ctx, &pkg, "cv1") {
            e.void(div, c"setVisibility", c"(I)V", &[int(8)]);
            e.drop_local(div);
        }
        let bar = find_by_res_name(e, decor, ctx, &pkg, "osm");
        let mut mapped: [Option<Obj>; TAB_COUNT] = [None; TAB_COUNT];
        let mut selected_slot = None;

        if let Some(bar) = bar {
            let stock_visible = e.bool(bar, c"isShown", c"()Z", &[]).unwrap_or(false)
                && e.int(bar, c"getVisibility", c"()I", &[]).unwrap_or(8) == 0;
            e.void(bar, c"setAlpha", c"(F)V", &[float(0.0)]);
            e.void(
                bar,
                c"setBackground",
                c"(Landroid/graphics/drawable/Drawable;)V",
                &[obj(null_mut())],
            );

            // Collect non-GONE children of #osm and map them to the 4 dock slots.
            let count = e.int(bar, c"getChildCount", c"()I", &[]).unwrap_or(0);
            let mut leftover = Vec::new();
            for i in 0..count.min(8) {
                let Some(child) = e.call(bar, c"getChildAt", c"(I)Landroid/view/View;", &[int(i)])
                else {
                    continue;
                };
                if e.int(child, c"getVisibility", c"()I", &[]).unwrap_or(8) == 8 {
                    e.drop_local(child);
                    continue;
                }
                // Make stock tabs INVISIBLE so edge taps never hit them while performClick() still works.
                e.void(child, c"setVisibility", c"(I)V", &[int(4)]);
                let mut desc = String::new();
                collect_view_text(e, child, 0, &mut desc);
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
                    if e.bool(v, c"isSelected", c"()Z", &[]).unwrap_or(false) {
                        selected_slot = Some(idx);
                        break;
                    }
                }
            }
            if let Ok(mut s) = DOCK.lock() {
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
                if let Some(sel) = selected_slot {
                    if !s.droplet.dragging && s.droplet.active != sel {
                        s.droplet.snap_to(sel);
                        s.animating = true;
                    }
                }
                if let Some(dock) = s.dock {
                    let vis = if stock_visible { 0 } else { 8 };
                    e.void(dock, c"setVisibility", c"(I)V", &[int(vis)]);
                }
            } else {
                for local in mapped.into_iter().flatten() {
                    e.drop_local(local);
                }
            }
            e.drop_local(bar);
        }
        Some(())
    });
}

fn update_tab_styles(e: Env, tabs: &[Option<Obj>; TAB_COUNT], active: usize) {
    for (i, tab) in tabs.iter().enumerate() {
        let Some(v) = *tab else { continue };
        let on = i == active;
        e.void(
            v,
            c"setTextColor",
            c"(I)V",
            &[int(if on { TAB_ACTIVE } else { TAB_IDLE })],
        );
        e.void(
            v,
            c"setTypeface",
            c"(Landroid/graphics/Typeface;I)V",
            &[obj(null_mut()), int(if on { 1 } else { 0 })],
        );
        let scale = if on { 1.03 } else { 0.96 };
        e.void(v, c"setScaleX", c"(F)V", &[float(scale)]);
        e.void(v, c"setScaleY", c"(F)V", &[float(scale)]);
    }
}

fn apply_droplet_transform(e: Env, drop: Obj, x: f32, sx: f32, sy: f32, dock_w: f32, pad: f32) {
    let slot_w = (dock_w - 2.0 * pad).max(1.0) / TAB_COUNT as f32;
    let tx = x * slot_w;
    e.void(drop, c"setTranslationX", c"(F)V", &[float(tx)]);
    e.void(drop, c"setScaleX", c"(F)V", &[float(sx)]);
    e.void(drop, c"setScaleY", c"(F)V", &[float(sy)]);
}

fn schedule_tick(e: Env, view: Obj, delay_ms: i64) {
    if let Some(r) = e.construct(c"rust/H", c"()V", &[]) {
        e.bool(
            view,
            c"postDelayed",
            c"(Ljava/lang/Runnable;J)Z",
            &[obj(r), long(delay_ms)],
        );
        e.drop_local(r);
    }
}

fn create_dock(e: Env, activity: Obj, decor: Obj) -> Option<()> {
    let density = e.density(activity).unwrap_or(2.5);
    let sw = screen_width(e, activity, density);
    let dock_w = (sw - dp(density, 32.0))
        .min(dp(density, 356.0))
        .max(dp(density, 260.0));
    let dock_h = dp(density, 54.0);
    let pad = dp(density, 5.0);
    let slot_w = ((dock_w - pad * 2) / TAB_COUNT as i32).max(1);
    let drop_h = dock_h - pad * 2;
    let bottom_margin = nav_bar_height(e, activity, density) + dp(density, 10.0);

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
    e.void(dock, c"setElevation", c"(F)V", &[float(density * 14.0)]);
    e.void(dock, c"setClipToOutline", c"(Z)V", &[boolean(true)]);
    e.void(dock, c"setClickable", c"(Z)V", &[boolean(true)]);
    set_gradient_bg(
        e,
        dock,
        GLASS_TOP,
        GLASS_BOT,
        GLASS_RIM,
        dock_h as f32 * 0.5,
        dp(density, 1.0).max(1),
    );

    // Liquid glass water-drop lens indicator behind tab labels.
    let drop = e.construct(
        c"android/view/View",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(drop, c"setId", c"(I)V", &[int(DOCK_DROP_ID)]);
    set_gradient_bg(
        e,
        drop,
        DROP_TOP,
        DROP_BOT,
        DROP_RIM,
        drop_h as f32 * 0.5,
        dp(density, 1.0).max(1),
    );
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
        e.void(tv, c"setTextSize", c"(F)V", &[float(12.0)]);
        e.void(tv, c"setGravity", c"(I)V", &[int(GRAVITY_CENTER)]);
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
        &[int(dock_w), int(dock_h), int(GRAVITY_BOTTOM_CENTER)],
    )?;
    e.void(
        dock_lp,
        c"setMargins",
        c"(IIII)V",
        &[int(0), int(0), int(0), int(bottom_margin)],
    );
    e.void(
        decor,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(dock), obj(dock_lp)],
    )?;

    update_tab_styles(e, &tab_globals, 0);
    if let Ok(mut s) = DOCK.lock() {
        drop_refs(e, &mut s);
        s.decor = e.global(decor);
        s.dock = e.global(dock);
        s.drop = e.global(drop);
        s.tabs = tab_globals;
        s.density = density;
        s.pad_px = pad as f32;
        s.dock_w_px = dock_w as f32;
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
            let (sx, sy, running) = s.droplet.step(dt);
            s.animating = running;
            if !running {
                s.last_tick_ms = 0;
            }
            Some((s.drop, s.droplet.x, sx, sy, s.dock_w_px, s.pad_px, running))
        } else {
            None
        };
        (decor, do_sync, anim)
    };

    let (decor, do_sync, anim) = work;
    let attached = e
        .bool(decor, c"isAttachedToWindow", c"()Z", &[])
        .unwrap_or(false);
    if !attached {
        if let Ok(mut s) = DOCK.lock() {
            s.animating = false;
        }
        return;
    }
    if let Some((Some(drop), x, sx, sy, dock_w, pad, running)) = anim {
        apply_droplet_transform(e, drop, x, sx, sy, dock_w, pad);
        if running {
            schedule_tick(e, decor, ANIM_STEP_MS);
        }
    }
    if do_sync {
        let focused = e
            .bool(decor, c"hasWindowFocus", c"()Z", &[])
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
        if e.int(view, c"getId", c"()I", &[])? != DOCK_ROOT_ID {
            return Some(());
        }
        handled = true;
        let action = e.int(event, c"getActionMasked", c"()I", &[])?;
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

        let (decor, drop, tabs, style_slot, click_target, start_anim, snap) = {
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
                    s.animating = true;
                    start_anim = true;
                }
                _ => {}
            }
            (
                s.decor,
                s.drop,
                s.tabs,
                style_slot,
                click_target,
                start_anim,
                (s.droplet.x, dock_w, pad),
            )
        };

        if let Some(slot) = style_slot {
            update_tab_styles(e, &tabs, slot);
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
