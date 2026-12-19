#![allow(non_snake_case)]
use crate::{
    jni::*, parse_range, preferences::*, speed_label, valid_path, AUTO_SCROLL_SECS, BOTTOM_LIFTS,
    GLASS_STYLES, SPEEDS,
};
use std::ptr::null_mut;

const BG_OLED: i32 = 0xFF000000_u32 as i32;
const BG_CARD: i32 = 0xFF11131B_u32 as i32;
const BG_INPUT: i32 = 0xFF181B26_u32 as i32;
const BG_PILL: i32 = 0xFF1C202D_u32 as i32;
const BORDER: i32 = 0xFF282E40_u32 as i32;
const ACCENT: i32 = 0xFFE11D48_u32 as i32;
const FG_PRIMARY: i32 = 0xFFF8FAFC_u32 as i32;
const FG_MUTED: i32 = 0xFF94A3B8_u32 as i32;
const FG_ON_ACCENT: i32 = 0xFFFFFFFF_u32 as i32;

const OPEN: i32 = 0x009f00;
const SAVE: i32 = 0x009f01;
const SPEED_BASE: i32 = 0x009f10;
const INTERVAL_BASE: i32 = 0x009f20;
const SPEN_1X_BTN: i32 = 0x009f30;
const SPEN_2X_BTN: i32 = 0x009f31;
const SPEN_HOLD_BTN: i32 = 0x009f32;
const TOGGLE_BASE: i32 = 0x009f40;
const INPUT_BASE: i32 = 0x009f60;
const LIFT_BASE: i32 = 0x009f70;
const GLASS_BASE: i32 = 0x009f80;

const TITLE: &str = "TikTok Rust";
const ACTIVITY: &CStr = c"com/bytedance/ies/ugc/aweme/commercialize/compliance/personalization/AdPersonalizationActivity";
const MARKER: &str = "rust.settings";
const GRAVITY_CENTER: i32 = 17;

const TOGGLES: &[(&str, &str, bool)] = &[
    (AUTO_SCROLL, "Auto-Scroll feed", false),
    ("remove_ads", "Remove feed ads & promo music", true),
    ("hide_shop", "Hide TikTok Shop posts", false),
    ("hide_live", "Hide livestreams & replays", false),
    ("hide_story", "Hide stories", false),
    ("hide_image", "Hide photo mode posts", false),
    (SPEN, "Enable S Pen controls", true),
    (WATERMARK, "Remove download watermark", true),
    (SHARE, "Clean query params on shared links", true),
    (UI_FULL_VIDEO, "Full-screen portrait video", true),
    (
        UI_AUTO_HIDE_DOCK,
        "Auto-hide dock after selecting tab",
        false,
    ),
];

#[derive(Clone, Copy)]
enum InputKind {
    Keywords,
    Range,
    Path,
}

const INPUTS: &[(&str, &str, &str, InputKind)] = &[
    (
        KEYWORDS,
        "Blocked keywords / hashtags",
        "Comma-separated, e.g. #ad, review",
        InputKind::Keywords,
    ),
    (
        DURATION,
        "Video duration range (seconds)",
        "e.g. 5-180 or blank for all",
        InputKind::Range,
    ),
    (
        VIEWS,
        "View count range",
        "e.g. 100-50000 or blank for all",
        InputKind::Range,
    ),
    (
        LIKES,
        "Like count range",
        "e.g. 50-10000 or blank for all",
        InputKind::Range,
    ),
    (
        PATH,
        "Download folder (DCIM, Movies, Pictures)",
        DEFAULT_PATH,
        InputKind::Path,
    ),
];

pub(crate) fn dp(density: f32, val: f32) -> i32 {
    (val * density).round() as i32
}

fn set_bg(e: Env, v: Obj, fill: i32, stroke: i32, radius: f32, stroke_w: i32) {
    let Some(bg) = e.construct(c"android/graphics/drawable/GradientDrawable", c"()V", &[]) else {
        return;
    };
    e.void(bg, c"setColor", c"(I)V", &[int(fill)]);
    e.void(bg, c"setCornerRadius", c"(F)V", &[float(radius)]);
    if stroke_w > 0 {
        e.void(bg, c"setStroke", c"(II)V", &[int(stroke_w), int(stroke)]);
    }
    e.void(
        v,
        c"setBackground",
        c"(Landroid/graphics/drawable/Drawable;)V",
        &[obj(bg)],
    );
    e.drop_local(bg);
}

pub(crate) fn toast(e: Env, ctx: Obj, msg: &str) {
    let Some(text) = e.string(msg) else {
        return;
    };
    if let Some(t) = e.static_obj(
        c"android/widget/Toast",
        c"makeText",
        c"(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",
        &[obj(ctx), text, int(0)],
    ) {
        e.void(t, c"show", c"()V", &[]);
        e.drop_local(t);
    }
}

fn view(e: Env, ctx: Obj, class: &CStr) -> Option<Obj> {
    e.construct(class, c"(Landroid/content/Context;)V", &[obj(ctx)])
}

fn add(e: Env, parent: Obj, child: Obj) -> Option<()> {
    e.void(
        parent,
        c"addView",
        c"(Landroid/view/View;II)V",
        &[obj(child), int(-1), int(-2)],
    )
}

fn add_margin(e: Env, parent: Obj, child: Obj, top: i32, bottom: i32) -> Option<()> {
    let lp = e.construct(
        c"android/widget/LinearLayout$LayoutParams",
        c"(II)V",
        &[int(-1), int(-2)],
    )?;
    e.void(
        lp,
        c"setMargins",
        c"(IIII)V",
        &[int(0), int(top), int(0), int(bottom)],
    );
    e.void(
        parent,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(child), obj(lp)],
    )
}

fn column(e: Env, ctx: Obj) -> Option<Obj> {
    let layout = view(e, ctx, c"android/widget/LinearLayout")?;
    e.void(layout, c"setOrientation", c"(I)V", &[int(1)])?;
    Some(layout)
}

fn row(e: Env, ctx: Obj) -> Option<Obj> {
    let layout = view(e, ctx, c"android/widget/LinearLayout")?;
    e.void(layout, c"setOrientation", c"(I)V", &[int(0)])?;
    Some(layout)
}

fn text(e: Env, widget: Obj, label: &str) -> Option<()> {
    e.void(
        widget,
        c"setText",
        c"(Ljava/lang/CharSequence;)V",
        &[e.string(label)?],
    )
}

fn styled_label(
    e: Env,
    ctx: Obj,
    parent: Obj,
    title: &str,
    size: f32,
    color: i32,
    bold: bool,
) -> Option<Obj> {
    let v = view(e, ctx, c"android/widget/TextView")?;
    text(e, v, title)?;
    e.void(v, c"setTextSize", c"(F)V", &[float(size)])?;
    e.void(v, c"setTextColor", c"(I)V", &[int(color)])?;
    if bold {
        e.void(
            v,
            c"setTypeface",
            c"(Landroid/graphics/Typeface;I)V",
            &[obj(null_mut()), int(1)],
        );
    }
    add(e, parent, v)?;
    Some(v)
}

fn card(e: Env, ctx: Obj, parent: Obj, density: f32, heading: &str) -> Option<Obj> {
    let box_view = column(e, ctx)?;
    let pad = dp(density, 16.0);
    e.void(
        box_view,
        c"setPadding",
        c"(IIII)V",
        &[int(pad), int(pad), int(pad), int(pad)],
    )?;
    set_bg(
        e,
        box_view,
        BG_CARD,
        BORDER,
        density * 16.0,
        dp(density, 1.0),
    );
    let title = styled_label(e, ctx, box_view, heading, 13.0, ACCENT, true)?;
    e.void(
        title,
        c"setPadding",
        c"(IIII)V",
        &[int(0), int(0), int(0), int(dp(density, 8.0))],
    );
    add_margin(e, parent, box_view, dp(density, 12.0), 0)?;
    Some(box_view)
}

fn add_switch(e: Env, ctx: Obj, parent: Obj, density: f32, r: &Runtime, idx: usize) -> Option<()> {
    let (key, label_txt, default) = TOGGLES[idx];
    let sw = view(e, ctx, c"android/widget/Switch")?;
    let listener = e.construct(c"rust/H", c"()V", &[])?;
    text(e, sw, label_txt)?;
    e.void(sw, c"setTextSize", c"(F)V", &[float(15.0)]);
    e.void(sw, c"setTextColor", c"(I)V", &[int(FG_PRIMARY)]);
    e.void(sw, c"setId", c"(I)V", &[int(TOGGLE_BASE + idx as i32)]);
    e.void(sw, c"setMinimumHeight", c"(I)V", &[int(dp(density, 48.0))]);
    e.void(
        sw,
        c"setChecked",
        c"(Z)V",
        &[boolean(r.toggle(e, key, default))],
    )?;
    e.void(
        sw,
        c"setOnClickListener",
        c"(Landroid/view/View$OnClickListener;)V",
        &[obj(listener)],
    )?;
    add(e, parent, sw)
}

fn style_pill(e: Env, pill: Obj, density: f32, active: bool) {
    let (fill, border, fg) = if active {
        (ACCENT, ACCENT, FG_ON_ACCENT)
    } else {
        (BG_PILL, BORDER, FG_PRIMARY)
    };
    set_bg(e, pill, fill, border, density * 12.0, dp(density, 1.0));
    e.void(pill, c"setTextColor", c"(I)V", &[int(fg)]);
}

fn add_pill_row(
    e: Env,
    ctx: Obj,
    parent: Obj,
    density: f32,
    base_id: i32,
    labels: &[&str],
    active_idx: usize,
) -> Option<()> {
    let container = row(e, ctx)?;
    let gap = dp(density, 8.0);
    for (i, &lbl) in labels.iter().enumerate() {
        let btn = view(e, ctx, c"android/widget/TextView")?;
        let listener = e.construct(c"rust/H", c"()V", &[])?;
        text(e, btn, lbl)?;
        e.void(btn, c"setId", c"(I)V", &[int(base_id + i as i32)]);
        e.void(btn, c"setTextSize", c"(F)V", &[float(13.0)]);
        e.void(
            btn,
            c"setTypeface",
            c"(Landroid/graphics/Typeface;I)V",
            &[obj(null_mut()), int(1)],
        );
        e.void(btn, c"setGravity", c"(I)V", &[int(GRAVITY_CENTER)]);
        e.void(btn, c"setMinimumHeight", c"(I)V", &[int(dp(density, 44.0))]);
        style_pill(e, btn, density, i == active_idx);
        e.void(
            btn,
            c"setOnClickListener",
            c"(Landroid/view/View$OnClickListener;)V",
            &[obj(listener)],
        )?;
        let lp = e.construct(
            c"android/widget/LinearLayout$LayoutParams",
            c"(IIF)V",
            &[int(0), int(-2), float(1.0)],
        )?;
        if i > 0 {
            e.void(
                lp,
                c"setMargins",
                c"(IIII)V",
                &[int(gap), int(0), int(0), int(0)],
            );
        }
        e.void(
            container,
            c"addView",
            c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
            &[obj(btn), obj(lp)],
        )?;
    }
    add_margin(e, parent, container, dp(density, 6.0), dp(density, 8.0))
}

fn add_action_button(
    e: Env,
    ctx: Obj,
    parent: Obj,
    density: f32,
    id: i32,
    prefix: &str,
    value: &str,
) -> Option<()> {
    let btn = view(e, ctx, c"android/widget/TextView")?;
    let listener = e.construct(c"rust/H", c"()V", &[])?;
    let pad_h = dp(density, 14.0);
    text(e, btn, &format!("{prefix}: {value}"))?;
    e.void(btn, c"setId", c"(I)V", &[int(id)]);
    e.void(btn, c"setTextSize", c"(F)V", &[float(14.0)]);
    e.void(btn, c"setTextColor", c"(I)V", &[int(FG_PRIMARY)]);
    e.void(btn, c"setGravity", c"(I)V", &[int(16)]);
    e.void(btn, c"setMinimumHeight", c"(I)V", &[int(dp(density, 48.0))]);
    e.void(
        btn,
        c"setPadding",
        c"(IIII)V",
        &[int(pad_h), int(0), int(pad_h), int(0)],
    );
    set_bg(e, btn, BG_PILL, BORDER, density * 12.0, dp(density, 1.0));
    e.void(
        btn,
        c"setOnClickListener",
        c"(Landroid/view/View$OnClickListener;)V",
        &[obj(listener)],
    )?;
    add_margin(e, parent, btn, dp(density, 6.0), 0)
}

fn add_input(e: Env, ctx: Obj, parent: Obj, density: f32, r: &Runtime, idx: usize) -> Option<()> {
    let (key, label_txt, hint, kind) = INPUTS[idx];
    let id = INPUT_BASE + idx as i32;
    let caption = styled_label(e, ctx, parent, label_txt, 13.0, FG_MUTED, false)?;
    e.void(
        caption,
        c"setPadding",
        c"(IIII)V",
        &[
            int(0),
            int(dp(density, 10.0)),
            int(0),
            int(dp(density, 4.0)),
        ],
    );
    e.void(caption, c"setLabelFor", c"(I)V", &[int(id)]);
    let input = view(e, ctx, c"android/widget/EditText")?;
    let value = match kind {
        InputKind::Path => r.read_path(e),
        InputKind::Keywords => r.text(e, key).unwrap_or_default(),
        InputKind::Range => r
            .text(e, key)
            .filter(|s| s != ALL && parse_range(s).is_some())
            .unwrap_or_default(),
    };
    let pad = dp(density, 12.0);
    e.void(input, c"setId", c"(I)V", &[int(id)]);
    e.void(input, c"setSingleLine", c"(Z)V", &[boolean(true)])?;
    e.void(input, c"setTextSize", c"(F)V", &[float(14.0)]);
    e.void(input, c"setTextColor", c"(I)V", &[int(FG_PRIMARY)]);
    e.void(input, c"setHintTextColor", c"(I)V", &[int(FG_MUTED)]);
    e.void(
        input,
        c"setHint",
        c"(Ljava/lang/CharSequence;)V",
        &[e.string(hint)?],
    )?;
    e.void(
        input,
        c"setMinimumHeight",
        c"(I)V",
        &[int(dp(density, 48.0))],
    );
    e.void(
        input,
        c"setPadding",
        c"(IIII)V",
        &[int(pad), int(pad), int(pad), int(pad)],
    );
    set_bg(e, input, BG_INPUT, BORDER, density * 10.0, dp(density, 1.0));
    text(e, input, &value)?;
    add(e, parent, input)
}

#[no_mangle]
extern "system" fn Java_rust_H_wrap(e: Env, _: Obj, fragment: Obj, content: Obj) -> Obj {
    wrap(e, fragment, content).unwrap_or(content)
}

fn wrap(e: Env, fragment: Obj, content: Obj) -> Option<Obj> {
    let tag = e.call(fragment, c"getTag", c"()Ljava/lang/String;", &[])?;
    if !e.read(tag)?.ends_with("-ROOT") || content.is_null() {
        return None;
    }
    let ctx = e.call(fragment, c"getContext", c"()Landroid/content/Context;", &[])?;
    let density = e.density(ctx).unwrap_or(2.5);
    let layout = column(e, ctx)?;
    e.void(layout, c"setFitsSystemWindows", c"(Z)V", &[boolean(true)])?;

    let banner = view(e, ctx, c"android/widget/TextView")?;
    let listener = e.construct(c"rust/H", c"()V", &[])?;
    text(e, banner, "TikTok Rust  •  Settings & Mod")?;
    e.void(banner, c"setId", c"(I)V", &[int(OPEN)]);
    e.void(banner, c"setTextSize", c"(F)V", &[float(15.0)]);
    e.void(banner, c"setTextColor", c"(I)V", &[int(FG_ON_ACCENT)]);
    e.void(
        banner,
        c"setTypeface",
        c"(Landroid/graphics/Typeface;I)V",
        &[obj(null_mut()), int(1)],
    );
    e.void(banner, c"setGravity", c"(I)V", &[int(GRAVITY_CENTER)]);
    e.void(
        banner,
        c"setMinimumHeight",
        c"(I)V",
        &[int(dp(density, 48.0))],
    );
    set_bg(e, banner, BG_CARD, ACCENT, density * 14.0, dp(density, 1.5));
    e.void(
        banner,
        c"setOnClickListener",
        c"(Landroid/view/View$OnClickListener;)V",
        &[obj(listener)],
    )?;
    let lp_b = e.construct(
        c"android/widget/LinearLayout$LayoutParams",
        c"(II)V",
        &[int(-1), int(-2)],
    )?;
    let m = dp(density, 12.0);
    e.void(
        lp_b,
        c"setMargins",
        c"(IIII)V",
        &[int(m), int(dp(density, 8.0)), int(m), int(dp(density, 8.0))],
    );
    e.void(
        layout,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(banner), obj(lp_b)],
    )?;

    let params = e.construct(
        c"android/widget/LinearLayout$LayoutParams",
        c"(IIF)V",
        &[int(-1), int(0), float(1.0)],
    )?;
    e.void(
        layout,
        c"addView",
        c"(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[obj(content), obj(params)],
    )?;
    e.void(content, c"setFitsSystemWindows", c"(Z)V", &[boolean(false)]);
    Some(layout)
}

fn open_settings(e: Env, ctx: Obj) -> Option<()> {
    let activity = e.class(ACTIVITY)?;
    let intent = e.construct(
        c"android/content/Intent",
        c"(Landroid/content/Context;Ljava/lang/Class;)V",
        &[obj(ctx), obj(activity)],
    )?;
    e.call(
        intent,
        c"putExtra",
        c"(Ljava/lang/String;Z)Landroid/content/Intent;",
        &[e.string(MARKER)?, boolean(true)],
    )?;
    e.void(
        ctx,
        c"startActivity",
        c"(Landroid/content/Intent;)V",
        &[obj(intent)],
    )
}

#[no_mangle]
extern "system" fn Java_rust_H_init(e: Env, _: Obj, activity: Obj) -> bool {
    init(e, activity).is_some()
}

fn init(e: Env, activity: Obj) -> Option<()> {
    let intent = e.call(activity, c"getIntent", c"()Landroid/content/Intent;", &[])?;
    if !e.bool(
        intent,
        c"getBooleanExtra",
        c"(Ljava/lang/String;Z)Z",
        &[e.string(MARKER)?, boolean(false)],
    )? {
        return None;
    }
    setup(e, activity)?;
    let r = RUNTIME.get()?;
    let density = e.density(activity).unwrap_or(2.5);

    let scroll = view(e, activity, c"android/widget/ScrollView")?;
    e.void(scroll, c"setFitsSystemWindows", c"(Z)V", &[boolean(true)])?;
    e.void(scroll, c"setBackgroundColor", c"(I)V", &[int(BG_OLED)]);

    let form = column(e, activity)?;
    let pad = dp(density, 16.0);
    e.void(
        form,
        c"setPadding",
        c"(IIII)V",
        &[int(pad), int(pad), int(pad), int(dp(density, 32.0))],
    )?;

    // Header
    styled_label(e, activity, form, TITLE, 26.0, FG_PRIMARY, true)?;
    styled_label(
        e,
        activity,
        form,
        concat!(
            "v",
            env!("CARGO_PKG_VERSION"),
            " • Switches & pills auto-save"
        ),
        13.0,
        FG_MUTED,
        false,
    )?;

    // 1. Playback Card
    let playback = card(e, activity, form, density, "PLAYBACK")?;
    styled_label(
        e,
        activity,
        playback,
        "Default playback speed",
        13.0,
        FG_MUTED,
        false,
    )?;
    let cur_speed = r.speed();
    let speed_idx = SPEEDS
        .iter()
        .position(|&s| (s - cur_speed).abs() < 0.05)
        .unwrap_or(0);
    add_pill_row(
        e,
        activity,
        playback,
        density,
        SPEED_BASE,
        &["1.0x", "1.25x", "1.5x", "2.0x"],
        speed_idx,
    )?;
    add_switch(e, activity, playback, density, r, 0)?; // Auto-Scroll
    styled_label(
        e,
        activity,
        playback,
        "Auto-Scroll mode (End = when video finishes)",
        13.0,
        FG_MUTED,
        false,
    )?;
    let cur_sec = r.auto_scroll_sec();
    let sec_idx = AUTO_SCROLL_SECS
        .iter()
        .position(|&s| s == cur_sec)
        .unwrap_or(0);
    add_pill_row(
        e,
        activity,
        playback,
        density,
        INTERVAL_BASE,
        &["End", "10s", "15s", "25s", "40s"],
        sec_idx,
    )?;

    // 1b. Liquid Glass UI Card
    if r.config.ui {
        let ui_card = card(e, activity, form, density, "LIQUID GLASS UI")?;
        add_switch(e, activity, ui_card, density, r, 9)?;
        add_switch(e, activity, ui_card, density, r, 10)?;
        styled_label(
            e,
            activity,
            ui_card,
            "Bottom UI lift (when dock is hidden)",
            13.0,
            FG_MUTED,
            false,
        )?;
        let cur_lift = r.bottom_lift();
        let lift_idx = BOTTOM_LIFTS
            .iter()
            .position(|&v| v == cur_lift)
            .unwrap_or(1);
        add_pill_row(
            e,
            activity,
            ui_card,
            density,
            LIFT_BASE,
            &["10dp", "17dp", "24dp"],
            lift_idx,
        )?;
        styled_label(
            e,
            activity,
            ui_card,
            "Dock glass opacity",
            13.0,
            FG_MUTED,
            false,
        )?;
        let style_idx = usize::from(r.glass_style()).min(GLASS_STYLES.len() - 1);
        add_pill_row(
            e,
            activity,
            ui_card,
            density,
            GLASS_BASE,
            &GLASS_STYLES,
            style_idx,
        )?;
    }

    // 2. Feed Filter Card
    if r.config.feed {
        let feed_card = card(e, activity, form, density, "FEED FILTER")?;
        for idx in 1..=5 {
            e.frame(24, || add_switch(e, activity, feed_card, density, r, idx))?;
        }
        for idx in 0..=3 {
            e.frame(24, || add_input(e, activity, feed_card, density, r, idx))?;
        }
    }

    // 3. S Pen Pro Card
    if r.config.spen {
        let spen_card = card(e, activity, form, density, "S PEN PRO")?;
        add_switch(e, activity, spen_card, density, r, 6)?;
        styled_label(
            e,
            activity,
            spen_card,
            "Tap a button below to cycle action",
            12.0,
            FG_MUTED,
            false,
        )?;
        add_action_button(
            e,
            activity,
            spen_card,
            density,
            SPEN_1X_BTN,
            "1x press",
            r.spen_1x().label(),
        )?;
        add_action_button(
            e,
            activity,
            spen_card,
            density,
            SPEN_2X_BTN,
            "2x press",
            r.spen_2x().label(),
        )?;
        add_action_button(
            e,
            activity,
            spen_card,
            density,
            SPEN_HOLD_BTN,
            "Hold / Swipe",
            r.spen_hold().label(),
        )?;
    }

    // 4. Downloads & Sharing Card
    if r.config.download || r.config.share {
        let dl_card = card(e, activity, form, density, "DOWNLOADS & SHARING")?;
        if r.config.download {
            add_switch(e, activity, dl_card, density, r, 7)?;
            add_input(e, activity, dl_card, density, r, 4)?;
        }
        if r.config.share {
            add_switch(e, activity, dl_card, density, r, 8)?;
        }
    }

    // Primary Save CTA for text fields
    let save_btn = view(e, activity, c"android/widget/TextView")?;
    let listener = e.construct(c"rust/H", c"()V", &[])?;
    text(e, save_btn, "Save text filters & path")?;
    e.void(save_btn, c"setId", c"(I)V", &[int(SAVE)]);
    e.void(save_btn, c"setTextSize", c"(F)V", &[float(15.0)]);
    e.void(save_btn, c"setTextColor", c"(I)V", &[int(FG_ON_ACCENT)]);
    e.void(
        save_btn,
        c"setTypeface",
        c"(Landroid/graphics/Typeface;I)V",
        &[obj(null_mut()), int(1)],
    );
    e.void(save_btn, c"setGravity", c"(I)V", &[int(GRAVITY_CENTER)]);
    e.void(
        save_btn,
        c"setMinimumHeight",
        c"(I)V",
        &[int(dp(density, 50.0))],
    );
    set_bg(e, save_btn, ACCENT, ACCENT, density * 14.0, 0);
    e.void(
        save_btn,
        c"setOnClickListener",
        c"(Landroid/view/View$OnClickListener;)V",
        &[obj(listener)],
    )?;
    add_margin(e, form, save_btn, dp(density, 18.0), dp(density, 12.0))?;

    styled_label(
        e,
        activity,
        form,
        "Based on ReVanced TikTok patches • GPL v3",
        12.0,
        FG_MUTED,
        false,
    )?;

    add(e, scroll, form)?;
    e.void(
        activity,
        c"setContentView",
        c"(Landroid/view/View;)V",
        &[obj(scroll)],
    )
}

fn save_inputs(e: Env, root: Obj) -> Option<()> {
    let r = RUNTIME.get()?;
    let editor = r.edit(e)?;
    for (idx, &(key, _, _, kind)) in INPUTS.iter().enumerate() {
        let Some(v) = e.call(
            root,
            c"findViewById",
            c"(I)Landroid/view/View;",
            &[int(INPUT_BASE + idx as i32)],
        ) else {
            continue;
        };
        let editable = e.call(v, c"getText", c"()Landroid/text/Editable;", &[])?;
        let raw = e.read(e.call(editable, c"toString", c"()Ljava/lang/String;", &[])?)?;
        let value = raw.trim();
        let value = match kind {
            InputKind::Keywords => value,
            InputKind::Range if value.is_empty() => ALL,
            InputKind::Range if parse_range(value).is_none() => {
                return error(e, v, "Enter a range like 5-180, or leave blank.")
            }
            InputKind::Path if !valid_path(value) => {
                return error(e, v, "Use a subfolder under DCIM, Movies or Pictures.")
            }
            _ => value,
        };
        editor.string(key, e.text(value)?)?;
    }
    editor.apply()?;
    r.refresh(e);
    Some(())
}

fn error(e: Env, widget: Obj, msg: &str) -> Option<()> {
    e.bool(widget, c"requestFocus", c"()Z", &[]);
    e.void(
        widget,
        c"setError",
        c"(Ljava/lang/CharSequence;)V",
        &[e.string(msg)?],
    );
    None
}

fn update_pill_group(e: Env, root: Obj, density: f32, base_id: i32, count: usize, selected: usize) {
    for i in 0..count {
        if let Some(p) = e.call(
            root,
            c"findViewById",
            c"(I)Landroid/view/View;",
            &[int(base_id + i as i32)],
        ) {
            style_pill(e, p, density, i == selected);
        }
    }
}

#[no_mangle]
extern "system" fn Java_rust_H_onClick(e: Env, _: Obj, button: Obj) {
    let _ = e.frame(24, || {
        let ctx = e.call(button, c"getContext", c"()Landroid/content/Context;", &[])?;
        let id = e.int(button, c"getId", c"()I", &[])?;
        let root = e.call(button, c"getRootView", c"()Landroid/view/View;", &[]);
        let density = e.density(ctx).unwrap_or(2.5);
        match id {
            OPEN => {
                open_settings(e, ctx);
            }
            SAVE => {
                if root.and_then(|v| save_inputs(e, v)).is_some() {
                    toast(e, ctx, "TikTok Rust settings saved");
                    e.void(ctx, c"finish", c"()V", &[]);
                }
            }
            id if (SPEED_BASE..SPEED_BASE + SPEEDS.len() as i32).contains(&id) => {
                let idx = (id - SPEED_BASE) as usize;
                if let Some(r) = RUNTIME.get() {
                    r.set_speed(e, SPEEDS[idx]);
                    if let Some(rv) = root {
                        update_pill_group(e, rv, density, SPEED_BASE, SPEEDS.len(), idx);
                    }
                    toast(
                        e,
                        ctx,
                        &format!("Default speed: {}", speed_label(SPEEDS[idx])),
                    );
                }
            }
            id if (INTERVAL_BASE..INTERVAL_BASE + AUTO_SCROLL_SECS.len() as i32).contains(&id) => {
                let idx = (id - INTERVAL_BASE) as usize;
                let secs = AUTO_SCROLL_SECS[idx];
                if let Some(r) = RUNTIME.get() {
                    r.set_auto_scroll_sec(e, secs);
                    if let Some(rv) = root {
                        update_pill_group(
                            e,
                            rv,
                            density,
                            INTERVAL_BASE,
                            AUTO_SCROLL_SECS.len(),
                            idx,
                        );
                    }
                    if secs == 0 {
                        toast(e, ctx, "Auto-Scroll: On video end");
                    } else {
                        toast(e, ctx, &format!("Auto-Scroll: {secs}s"));
                    }
                }
            }
            id if (LIFT_BASE..LIFT_BASE + BOTTOM_LIFTS.len() as i32).contains(&id) => {
                let idx = (id - LIFT_BASE) as usize;
                let lift = BOTTOM_LIFTS[idx];
                if let Some(r) = RUNTIME.get() {
                    r.set_bottom_lift(e, lift);
                    if let Some(rv) = root {
                        update_pill_group(e, rv, density, LIFT_BASE, BOTTOM_LIFTS.len(), idx);
                    }
                    toast(e, ctx, &format!("Bottom UI lift: {lift}dp"));
                }
            }
            id if (GLASS_BASE..GLASS_BASE + GLASS_STYLES.len() as i32).contains(&id) => {
                let idx = (id - GLASS_BASE) as usize;
                if let Some(r) = RUNTIME.get() {
                    r.set_glass_style(e, idx as u8);
                    if let Some(rv) = root {
                        update_pill_group(e, rv, density, GLASS_BASE, GLASS_STYLES.len(), idx);
                    }
                    toast(e, ctx, &format!("Dock glass: {}", GLASS_STYLES[idx]));
                }
            }
            SPEN_1X_BTN | SPEN_2X_BTN | SPEN_HOLD_BTN => {
                if let Some(r) = RUNTIME.get() {
                    let (key, prefix, cur) = match id {
                        SPEN_1X_BTN => (SPEN_1X, "1x press", r.spen_1x()),
                        SPEN_2X_BTN => (SPEN_2X, "2x press", r.spen_2x()),
                        _ => (SPEN_HOLD, "Hold / Swipe", r.spen_hold()),
                    };
                    let next = cur.next_cycle();
                    r.set_spen_action(e, key, next);
                    let _ = text(e, button, &format!("{prefix}: {}", next.label()));
                }
            }
            id if (TOGGLE_BASE..TOGGLE_BASE + TOGGLES.len() as i32).contains(&id) => {
                let idx = (id - TOGGLE_BASE) as usize;
                let (key, _, _) = TOGGLES[idx];
                if let (Some(r), Some(checked)) =
                    (RUNTIME.get(), e.bool(button, c"isChecked", c"()Z", &[]))
                {
                    r.set_toggle(e, key, checked);
                }
            }
            _ => {}
        }
        Some(())
    });
}
