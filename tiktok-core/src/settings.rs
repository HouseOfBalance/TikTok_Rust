#![allow(non_snake_case)]
use crate::{jni::*, parse_range, preferences::*, valid_path};

const OPEN: i32 = 0x009f00;
const SAVE: i32 = OPEN + 1;
const TITLE: &str = "TikTok Rust settings";
const ACTIVITY:&CStr=c"com/bytedance/ies/ugc/aweme/commercialize/compliance/personalization/AdPersonalizationActivity";
const MARKER: &str = "rust.settings";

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

fn column(e: Env, ctx: Obj) -> Option<Obj> {
    let layout = view(e, ctx, c"android/widget/LinearLayout")?;
    e.void(layout, c"setOrientation", c"(I)V", &[int(1)])?;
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

fn label(e: Env, ctx: Obj, parent: Obj, title: &str, size: f32) -> Option<Obj> {
    let v = view(e, ctx, c"android/widget/TextView")?;
    text(e, v, title)?;
    e.void(v, c"setTextSize", c"(F)V", &[Arg { f: size }])?;
    add(e, parent, v)?;
    Some(v)
}

fn button(e: Env, ctx: Obj, parent: Obj, id: i32, title: &str) -> Option<()> {
    let v = view(e, ctx, c"android/widget/Button")?;
    let listener = e.construct(c"rust/H", c"()V", &[])?;
    text(e, v, title)?;
    e.void(v, c"setId", c"(I)V", &[int(id)])?;
    e.void(
        v,
        c"setMinimumHeight",
        c"(I)V",
        &[int((48. * e.density(ctx)?) as i32)],
    )?;
    e.void(
        v,
        c"setOnClickListener",
        c"(Landroid/view/View$OnClickListener;)V",
        &[obj(listener)],
    )?;
    add(e, parent, v)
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
    let layout = column(e, ctx)?;
    e.void(layout, c"setFitsSystemWindows", c"(Z)V", &[boolean(true)])?;
    button(e, ctx, layout, OPEN, TITLE)?;
    let params = e.construct(
        c"android/widget/LinearLayout$LayoutParams",
        c"(IIF)V",
        &[int(-1), int(0), Arg { f: 1.0 }],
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

fn open(e: Env, ctx: Obj) -> Option<()> {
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

enum Field {
    Toggle(bool),
    Range,
    Path,
}

struct Section {
    title: &'static str,
    fields: &'static [(&'static str, &'static str, Field)],
}

impl Runtime {
    fn sections(&self) -> impl Iterator<Item = Section> {
        use Field::*;
        [
            self.config.feed.then_some(Section {
                title: "Feed",
                fields: &[
                    ("remove_ads", "Remove feed ads", Toggle(true)),
                    ("hide_shop", "Hide TikTok Shop", Toggle(false)),
                    ("hide_live", "Hide livestreams and replays", Toggle(false)),
                    ("hide_story", "Hide stories", Toggle(false)),
                    ("hide_image", "Hide photo posts", Toggle(false)),
                    (VIEWS, "View count range", Range),
                    (LIKES, "Like count range", Range),
                ],
            }),
            self.config.download.then_some(Section {
                title: "Downloads",
                fields: &[
                    (WATERMARK, "Remove watermark", Toggle(true)),
                    (PATH, "Folder under DCIM, Movies or Pictures", Path),
                ],
            }),
            self.config.share.then_some(Section {
                title: "Sharing",
                fields: &[(
                    SHARE,
                    "Remove query parameters from shared links",
                    Toggle(true),
                )],
            }),
            self.config.spen.then_some(Section {
                title: "S Pen",
                fields: &[(
                    SPEN,
                    "1x Next, 2x Prev, Hold/Swipe-left Profile",
                    Toggle(true),
                )],
            }),
        ]
        .into_iter()
        .flatten()
    }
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
    let scroll = view(e, activity, c"android/widget/ScrollView")?;
    e.void(scroll, c"setFitsSystemWindows", c"(Z)V", &[boolean(true)])?;
    let form = column(e, activity)?;
    let unit = (8. * e.density(activity)?).round() as i32;
    let pad = int(unit * 2);
    e.void(form, c"setPadding", c"(IIII)V", &[pad; 4])?;
    label(e, activity, form, TITLE, 24.)?;
    let mut id = SAVE;
    for section in r.sections() {
        let title = label(e, activity, form, section.title, 20.)?;
        e.void(
            title,
            c"setPadding",
            c"(IIII)V",
            &[int(0), pad, int(0), int(unit)],
        )?;
        for (key, title, kind) in section.fields {
            id += 1;
            e.frame(32, || {
                let widget = match kind {
                    Field::Toggle(default) => {
                        let toggle = view(e, activity, c"android/widget/Switch")?;
                        text(e, toggle, title)?;
                        e.void(
                            toggle,
                            c"setChecked",
                            c"(Z)V",
                            &[boolean(r.toggle(e, key, *default))],
                        )?;
                        toggle
                    }
                    Field::Range | Field::Path => {
                        let caption = label(e, activity, form, title, 16.)?;
                        e.void(caption, c"setLabelFor", c"(I)V", &[int(id)])?;
                        let input = view(e, activity, c"android/widget/EditText")?;
                        let (hint, value) = match kind {
                            Field::Path => (DEFAULT_PATH, r.read_path(e)),
                            _ => (
                                "100-5000 or blank for all",
                                r.text(e, key)
                                    .filter(|s| s != ALL && parse_range(s).is_some())
                                    .unwrap_or_default(),
                            ),
                        };
                        e.void(input, c"setSingleLine", c"(Z)V", &[boolean(true)])?;
                        e.void(
                            input,
                            c"setHint",
                            c"(Ljava/lang/CharSequence;)V",
                            &[e.string(hint)?],
                        )?;
                        text(e, input, &value)?;
                        input
                    }
                };
                e.void(widget, c"setId", c"(I)V", &[int(id)])?;
                e.void(widget, c"setMinimumHeight", c"(I)V", &[int(unit * 7)])?;
                add(e, form, widget)
            })?;
        }
    }
    button(e, activity, form, SAVE, "Save settings")?;
    label(e, activity, form, "About", 20.)?;
    label(
        e,
        activity,
        form,
        concat!(
            "TikTok Rust ",
            env!("CARGO_PKG_VERSION"),
            "\nBased on the ReVanced TikTok patches. Licensed under GPL v3."
        ),
        14.,
    )?;
    add(e, scroll, form)?;
    e.void(
        activity,
        c"setContentView",
        c"(Landroid/view/View;)V",
        &[obj(scroll)],
    )
}

fn save(e: Env, form: Obj) -> Option<()> {
    let r = RUNTIME.get()?;
    let editor = r.edit(e)?;
    let mut id = SAVE;
    for (key, _, kind) in r.sections().flat_map(|s| s.fields) {
        id += 1;
        let v = e.call(form, c"findViewById", c"(I)Landroid/view/View;", &[int(id)])?;
        match kind {
            Field::Toggle(_) => editor.toggle(key, e.bool(v, c"isChecked", c"()Z", &[])?)?,
            Field::Range | Field::Path => {
                let editable = e.call(v, c"getText", c"()Landroid/text/Editable;", &[])?;
                let raw = e.read(e.call(editable, c"toString", c"()Ljava/lang/String;", &[])?)?;
                let value = raw.trim();
                let value = match kind {
                    Field::Range if value.is_empty() => ALL,
                    Field::Range if parse_range(value).is_none() => {
                        return error(e, v, "Enter a range such as 100-5000, or leave blank.")
                    }
                    Field::Path if !valid_path(value) => {
                        return error(e, v, "Use a subfolder such as DCIM/TikTok.")
                    }
                    _ => value,
                };
                editor.string(key, e.text(value)?)?;
            }
        }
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

#[no_mangle]
extern "system" fn Java_rust_H_onClick(e: Env, _: Obj, button: Obj) {
    let Some(ctx) = e.call(button, c"getContext", c"()Landroid/content/Context;", &[]) else {
        return;
    };
    match e.int(button, c"getId", c"()I", &[]) {
        Some(OPEN) => {
            open(e, ctx);
        }
        Some(SAVE) => {
            let form = e.call(button, c"getParent", c"()Landroid/view/ViewParent;", &[]);
            if form.and_then(|v| save(e, v)).is_some() {
                e.void(ctx, c"finish", c"()V", &[]);
            }
        }
        _ => {}
    }
}
