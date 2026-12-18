use crate::{
    jni::*,
    next_speed,
    preferences::*,
    settings::{
        dp, open_settings, set_bg, toast, ACCENT, BG_HUD, BG_PILL, BORDER, BORDER_HUD,
        FG_ON_ACCENT, FG_PRIMARY,
    },
    speed_label,
};

pub const HUD_ROOT: i32 = 0x009f80;
pub const HUD_TOGGLE: i32 = 0x009f81;
pub const HUD_BAR: i32 = 0x009f82;
pub const HUD_SPEED: i32 = 0x009f83;
pub const HUD_AUTO: i32 = 0x009f84;
pub const HUD_CFG: i32 = 0x009f85;

const VIS_VISIBLE: i32 = 0;
const VIS_GONE: i32 = 8;
const GRAVITY_TOP_LEFT: i32 = 0x33;
const GRAVITY_CENTER: i32 = 17;

fn hud_button(
    e: Env,
    ctx: Obj,
    density: f32,
    id: i32,
    label: &str,
    desc: &str,
    fill: i32,
) -> Option<Obj> {
    let btn = e.construct(
        c"android/widget/TextView",
        c"(Landroid/content/Context;)V",
        &[obj(ctx)],
    )?;
    let listener = e.construct(c"rust/H", c"()V", &[])?;
    let h_pad = dp(density, 12.0);
    let min_h = dp(density, 40.0);
    let min_w = dp(density, 44.0);
    e.void(btn, c"setId", c"(I)V", &[int(id)]);
    e.void(
        btn,
        c"setText",
        c"(Ljava/lang/CharSequence;)V",
        &[e.string(label)?],
    );
    e.void(
        btn,
        c"setContentDescription",
        c"(Ljava/lang/CharSequence;)V",
        &[e.string(desc)?],
    );
    e.void(btn, c"setTextSize", c"(F)V", &[float(12.0)]);
    e.void(btn, c"setTextColor", c"(I)V", &[int(FG_ON_ACCENT)]);
    e.void(
        btn,
        c"setTypeface",
        c"(Landroid/graphics/Typeface;I)V",
        &[obj(std::ptr::null_mut()), int(1)],
    );
    e.void(btn, c"setGravity", c"(I)V", &[int(GRAVITY_CENTER)]);
    e.void(btn, c"setMinimumHeight", c"(I)V", &[int(min_h)]);
    e.void(btn, c"setMinimumWidth", c"(I)V", &[int(min_w)]);
    e.void(
        btn,
        c"setPadding",
        c"(IIII)V",
        &[int(h_pad), int(0), int(h_pad), int(0)],
    );
    set_bg(e, btn, fill, BORDER_HUD, density * 20.0, dp(density, 1.0));
    e.void(
        btn,
        c"setOnClickListener",
        c"(Landroid/view/View$OnClickListener;)V",
        &[obj(listener)],
    );
    Some(btn)
}

fn style_auto(e: Env, btn: Obj, density: f32, active: bool) {
    let fill = if active { ACCENT } else { BG_PILL };
    let border = if active { ACCENT } else { BORDER };
    set_bg(e, btn, fill, border, density * 16.0, dp(density, 1.0));
    if let Some(s) = e.string(if active { "AUTO ON" } else { "AUTO" }) {
        e.void(btn, c"setText", c"(Ljava/lang/CharSequence;)V", &[s]);
    }
}

pub(crate) fn refresh(e: Env, root: Obj) {
    let Some(hud) = e.call(
        root,
        c"findViewById",
        c"(I)Landroid/view/View;",
        &[int(HUD_ROOT)],
    ) else {
        return;
    };
    let Some(ctx) = e.call(hud, c"getContext", c"()Landroid/content/Context;", &[]) else {
        return;
    };
    let density = e.density(ctx).unwrap_or(2.5);
    let speed = RUNTIME.get().map_or(1.0, Runtime::speed);
    let auto_on = RUNTIME.get().is_some_and(Runtime::auto_scroll);
    if let Some(speed_btn) = e.call(
        hud,
        c"findViewById",
        c"(I)Landroid/view/View;",
        &[int(HUD_SPEED)],
    ) {
        if let Some(s) = e.string(speed_label(speed)) {
            e.void(speed_btn, c"setText", c"(Ljava/lang/CharSequence;)V", &[s]);
        }
    }
    if let Some(auto_btn) = e.call(
        hud,
        c"findViewById",
        c"(I)Landroid/view/View;",
        &[int(HUD_AUTO)],
    ) {
        style_auto(e, auto_btn, density, auto_on);
    }
}

pub(crate) fn attach(e: Env, activity: Obj, decor: Obj) {
    let show = RUNTIME.get().is_none_or(Runtime::hud_pill);
    let existing = e.call(
        decor,
        c"findViewById",
        c"(I)Landroid/view/View;",
        &[int(HUD_ROOT)],
    );
    if !show {
        if let Some(view) = existing {
            e.void(decor, c"removeView", c"(Landroid/view/View;)V", &[obj(view)]);
        }
        return;
    }
    if existing.is_some() {
        refresh(e, decor);
        return;
    }
    let _ = mount(e, activity, decor);
}

fn mount(e: Env, activity: Obj, decor: Obj) -> Option<()> {
    let density = e.density(activity).unwrap_or(2.5);
    let root = e.construct(
        c"android/widget/LinearLayout",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(root, c"setId", c"(I)V", &[int(HUD_ROOT)]);
    e.void(root, c"setOrientation", c"(I)V", &[int(0)]);
    let pad = dp(density, 4.0);
    e.void(
        root,
        c"setPadding",
        c"(IIII)V",
        &[int(pad), int(pad), int(pad), int(pad)],
    );
    set_bg(e, root, BG_HUD, BORDER_HUD, density * 24.0, dp(density, 1.0));

    let toggle = hud_button(
        e,
        activity,
        density,
        HUD_TOGGLE,
        "TR",
        "Toggle TikTok Rust quick controls",
        ACCENT,
    )?;
    e.void(
        root,
        c"addView",
        c"(Landroid/view/View;)V",
        &[obj(toggle)],
    );

    let bar = e.construct(
        c"android/widget/LinearLayout",
        c"(Landroid/content/Context;)V",
        &[obj(activity)],
    )?;
    e.void(bar, c"setId", c"(I)V", &[int(HUD_BAR)]);
    e.void(bar, c"setOrientation", c"(I)V", &[int(0)]);
    e.void(bar, c"setVisibility", c"(I)V", &[int(VIS_GONE)]);

    let speed = RUNTIME.get().map_or(1.0, Runtime::speed);
    let auto_on = RUNTIME.get().is_some_and(Runtime::auto_scroll);
    let gap = dp(density, 6.0);

    let speed_btn = hud_button(
        e,
        activity,
        density,
        HUD_SPEED,
        speed_label(speed),
        "Cycle playback speed",
        BG_PILL,
    )?;
    let auto_btn = hud_button(
        e,
        activity,
        density,
        HUD_AUTO,
        if auto_on { "AUTO ON" } else { "AUTO" },
        "Toggle Auto-Scroll",
        if auto_on { ACCENT } else { BG_PILL },
    )?;
    let cfg_btn = hud_button(
        e,
        activity,
        density,
        HUD_CFG,
        "CFG",
        "Open TikTok Rust settings",
        BG_PILL,
    )?;
    e.void(cfg_btn, c"setTextColor", c"(I)V", &[int(FG_PRIMARY)]);

    for btn in [speed_btn, auto_btn, cfg_btn] {
        let lp = e.construct(
            c"android/widget/LinearLayout$LayoutParams",
            c"(II)V",
            &[int(-2), int(-2)],
        )?;
        e.void(
            lp,
            c"setMargins",
            c"(IIII)V",
            &[int(gap), int(0), int(0), int(0)],
        );
        e.void(
            bar,
            c"addView",
            c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
            &[obj(btn), obj(lp)],
        );
    }

    e.void(root, c"addView", c"(Landroid/view/View;)V", &[obj(bar)]);

    let params = e.construct(
        c"android/widget/FrameLayout$LayoutParams",
        c"(III)V",
        &[int(-2), int(-2), int(GRAVITY_TOP_LEFT)],
    )?;
    e.void(
        params,
        c"setMargins",
        c"(IIII)V",
        &[
            int(dp(density, 12.0)),
            int(dp(density, 48.0)),
            int(0),
            int(0),
        ],
    );
    e.void(
        decor,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(root), obj(params)],
    )
}

pub(crate) fn on_click(e: Env, ctx: Obj, button: Obj, id: i32) -> bool {
    let root = e.call(button, c"getRootView", c"()Landroid/view/View;", &[]);
    match id {
        HUD_TOGGLE => {
            if let Some(bar) = root.and_then(|r| {
                e.call(
                    r,
                    c"findViewById",
                    c"(I)Landroid/view/View;",
                    &[int(HUD_BAR)],
                )
            }) {
                let vis = e.int(bar, c"getVisibility", c"()I", &[]).unwrap_or(VIS_GONE);
                let next = if vis == VIS_VISIBLE {
                    VIS_GONE
                } else {
                    VIS_VISIBLE
                };
                e.void(bar, c"setVisibility", c"(I)V", &[int(next)]);
            }
            true
        }
        HUD_SPEED => {
            if let Some(r) = RUNTIME.get() {
                let next = next_speed(r.speed());
                r.set_speed(e, next);
                if let Some(rv) = root {
                    refresh(e, rv);
                }
                toast(e, ctx, &format!("Speed: {}", speed_label(next)));
            }
            true
        }
        HUD_AUTO => {
            if let Some(r) = RUNTIME.get() {
                let next = !r.auto_scroll();
                r.set_auto_scroll(e, next);
                if let Some(rv) = root {
                    crate::spen::sync_auto_scroll(e, None, rv);
                    refresh(e, rv);
                }
                toast(
                    e,
                    ctx,
                    if next {
                        "Auto-Scroll ON"
                    } else {
                        "Auto-Scroll OFF"
                    },
                );
            }
            true
        }
        HUD_CFG => {
            open_settings(e, ctx);
            true
        }
        _ => false,
    }
}
