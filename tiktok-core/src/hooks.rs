#![allow(non_snake_case)]
use crate::{jni::*, preferences::*, Filters};
use std::{ffi::CString, ptr::null_mut};

#[no_mangle]
extern "system" fn Java_rust_H_context(e: Env, _: Obj, context: Obj) {
    setup(e, context);
}

#[no_mangle]
extern "system" fn Java_rust_H_sanitize(e: Env, _: Obj, input: Obj) -> Obj {
    if input.is_null() || RUNTIME.get().is_some_and(|r| !r.toggle(e, SHARE, true)) {
        return input;
    }
    let Some(text) = e.read(input) else {
        return input;
    };
    if !text.contains('?') {
        return input;
    }
    let clean = crate::sanitize(&text);
    if clean == text {
        input
    } else {
        e.text(&clean).unwrap_or(input)
    }
}

fn sim(e: Env, input: Obj, index: usize) -> Obj {
    RUNTIME
        .get()
        .and_then(|r| r.sim_value(e, index))
        .unwrap_or(input)
}

#[no_mangle]
extern "system" fn Java_rust_H_country(e: Env, _: Obj, input: Obj) -> Obj {
    sim(e, input, 0)
}
#[no_mangle]
extern "system" fn Java_rust_H_operator(e: Env, _: Obj, input: Obj) -> Obj {
    sim(e, input, 1)
}
#[no_mangle]
extern "system" fn Java_rust_H_carrier(e: Env, _: Obj, input: Obj) -> Obj {
    sim(e, input, 2)
}

#[no_mangle]
extern "system" fn Java_rust_H_path(e: Env, _: Obj) -> Obj {
    match RUNTIME.get() {
        Some(r) => e.text(&r.path(e)),
        None => e.text(DEFAULT_PATH),
    }
    .unwrap_or(null_mut())
}

#[no_mangle]
extern "system" fn Java_rust_H_watermark(e: Env, _: Obj) -> bool {
    RUNTIME.get().is_none_or(|r| r.toggle(e, WATERMARK, true))
}

#[no_mangle]
extern "system" fn Java_rust_H_speed(e: Env, _: Obj, value: f32) {
    if let Some(r) = RUNTIME.get() {
        r.set_speed(e, value);
    }
}

#[no_mangle]
extern "system" fn Java_rust_H_getSpeed(_: Env, _: Obj) -> f32 {
    RUNTIME.get().map_or(1.0, Runtime::speed)
}

#[no_mangle]
extern "system" fn Java_rust_H_clear(e: Env, _: Obj, value: bool) {
    if let Some(r) = RUNTIME.get() {
        r.set_clear(e, value);
    }
}

#[no_mangle]
extern "system" fn Java_rust_H_getClear(_: Env, _: Obj) -> bool {
    RUNTIME.get().is_some_and(Runtime::clear)
}

#[no_mangle]
extern "system" fn Java_rust_H_restoreClear(e: Env, class: Obj, name: Obj) {
    if Java_rust_H_getClear(e, class) {
        post(e, name);
    }
}

fn post(e: Env, name: Obj) -> Option<()> {
    let name = CString::new(e.read(name)?).ok()?;
    if !name.to_bytes().is_ascii() {
        return None;
    }
    let source = e.string("")?;
    let action = e.string("long_press")?;
    let event = e
        .construct(
            &name,
            c"(ZILjava/lang/String;Ljava/lang/String;)V",
            &[boolean(true), int(0), source, action],
        )
        .or_else(|| {
            e.construct(
                &name,
                c"(ILjava/lang/String;Ljava/lang/String;Z)V",
                &[int(0), source, action, boolean(true)],
            )
        })?;
    e.call(
        event,
        c"post",
        c"()Lcom/ss/android/ugc/governance/eventbus/IEvent;",
        &[],
    )?;
    Some(())
}

#[no_mangle]
extern "system" fn Java_rust_H_feed(e: Env, _: Obj, list: Obj) {
    filter(e, list, false);
}

#[no_mangle]
extern "system" fn Java_rust_H_follow(e: Env, _: Obj, list: Obj) {
    filter(e, list, true);
}

fn aweme_flag(e: Env, aweme: Obj, name: &CStr) -> bool {
    // 48.0.4 moved these predicates to Kotlin extension functions.
    let owner = match name.to_bytes() {
        b"isLive" => Some(c"com/ss/android/ugc/aweme/feed/model/AwemeSaaSExtKt"),
        b"isImage" | b"isPhotoMode" => Some(c"com/ss/android/ugc/aweme/feed/model/AwemeExtKt"),
        _ => None,
    };
    owner
        .and_then(|class| {
            e.static_bool(
                class,
                name,
                c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z",
                &[obj(aweme)],
            )
        })
        .or_else(|| e.bool(aweme, name, c"()Z", &[]))
        .unwrap_or(false)
}

fn filter(e: Env, list: Obj, following: bool) -> Option<()> {
    let items = e.field(list, c"items", c"Ljava/util/List;").or_else(|| {
        if following {
            e.field(list, c"mItems", c"Ljava/util/List;")
        } else {
            None
        }
    })?;
    let iterator = e.call(items, c"iterator", c"()Ljava/util/Iterator;", &[])?;
    let rules = RUNTIME.get().map_or_else(
        || Filters {
            ads: true,
            ..Filters::default()
        },
        |r| r.filters(e),
    );
    let mut removed = false;
    while e.bool(iterator, c"hasNext", c"()Z", &[])? {
        e.frame(|| {
            let item = e.nullable(iterator, c"next", c"()Ljava/lang/Object;", &[])?;
            if item.is_null() {
                return Some(());
            }
            let aweme = if following {
                let Some(a) = e.field(
                    item,
                    c"aweme",
                    c"Lcom/ss/android/ugc/aweme/feed/model/Aweme;",
                ) else {
                    return Some(());
                };
                a
            } else {
                item
            };
            if rules.rejects(
                |name| aweme_flag(e, aweme, name),
                || {
                    let stats = e.call(
                        aweme,
                        c"getStatistics",
                        c"()Lcom/ss/android/ugc/aweme/feed/model/AwemeStatistics;",
                        &[],
                    )?;
                    Some((
                        e.long(stats, c"getPlayCount", c"()J", &[])?,
                        e.long(stats, c"getDiggCount", c"()J", &[])?,
                    ))
                },
                || e.read(e.call(aweme, c"getShareUrl", c"()Ljava/lang/String;", &[])?),
            ) {
                e.void(iterator, c"remove", c"()V", &[])?;
                removed = true;
            }
            Some(())
        })?;
    }
    if removed && RUNTIME.get().is_some_and(|r| r.toggle(e, DEBUG, false)) {
        e.log("Filtered feed items");
    }
    Some(())
}

#[no_mangle]
extern "system" fn Java_rust_H_redirect(e: Env, class: Obj, intent: Obj) -> Obj {
    if intent.is_null() {
        return intent;
    }
    redirect(e, class, intent).unwrap_or(intent)
}

fn redirect(e: Env, class: Obj, intent: Obj) -> Option<Obj> {
    let app = RUNTIME.get()?.app;
    let copy = e.construct(
        c"android/content/Intent",
        c"(Landroid/content/Intent;)V",
        &[obj(intent)],
    )?;
    e.call(
        copy,
        c"setComponent",
        c"(Landroid/content/ComponentName;)Landroid/content/Intent;",
        &[obj(null_mut())],
    )?;
    e.call(
        copy,
        c"setPackage",
        c"(Ljava/lang/String;)Landroid/content/Intent;",
        &[e.string("app.revanced.android.gms")?],
    )?;
    let manager = e.call(
        app,
        c"getPackageManager",
        c"()Landroid/content/pm/PackageManager;",
        &[],
    )?;
    e.call(
        copy,
        c"resolveActivity",
        c"(Landroid/content/pm/PackageManager;)Landroid/content/ComponentName;",
        &[obj(manager)],
    )?;
    let mut config = e.nullable(intent, c"getExtras", c"()Landroid/os/Bundle;", &[])?;
    if !config.is_null() {
        let bundle = e.class(c"android/os/Bundle")?;
        let loader = e.call(class, c"getClassLoader", c"()Ljava/lang/ClassLoader;", &[])?;
        let key = e.string("config")?;
        // Bound traversal in case a malformed Bundle references itself.
        for _ in 0..16 {
            if !e.instance_of(config, bundle) {
                break;
            }
            e.void(
                config,
                c"setClassLoader",
                c"(Ljava/lang/ClassLoader;)V",
                &[obj(loader)],
            )?;
            config = e.nullable(
                config,
                c"getParcelable",
                c"(Ljava/lang/String;)Landroid/os/Parcelable;",
                &[key],
            )?;
        }
        if e.instance_of(config, bundle) {
            return None;
        }
        if !config.is_null() {
            e.call(
                copy,
                c"putExtra",
                c"(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
                &[key, obj(config)],
            )?;
        }
    }
    Some(copy)
}
