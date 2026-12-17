#![allow(non_snake_case)]
use crate::{jni::*, preferences::*, Filters};
use std::ptr::null_mut;

#[no_mangle]
extern "system" fn Java_rust_H_context(e: Env, _: Obj, context: Obj) {
    setup(e, context);
}

#[no_mangle]
extern "system" fn Java_rust_H_sanitize(e: Env, _: Obj, input: Obj) -> Obj {
    if input.is_null() || RUNTIME.get().is_some_and(|r| !r.share()) {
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

#[no_mangle]
extern "system" fn Java_rust_H_path(e: Env, _: Obj) -> Obj {
    match RUNTIME.get() {
        Some(r) => e.text(&r.cached_path()),
        None => e.text(DEFAULT_PATH),
    }
    .unwrap_or(null_mut())
}

#[no_mangle]
extern "system" fn Java_rust_H_watermark(_: Env, _: Obj) -> bool {
    RUNTIME.get().is_none_or(Runtime::watermark)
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
extern "system" fn Java_rust_H_feed(e: Env, _: Obj, list: Obj) {
    filter(e, list, false);
}

#[no_mangle]
extern "system" fn Java_rust_H_follow(e: Env, _: Obj, list: Obj) {
    filter(e, list, true);
}

struct BatchIds {
    aweme_cls: Option<Obj>,
    follow_aweme: Option<FieldId>,
    is_ad: Option<MethodId>,
    is_promo: Option<MethodId>,
    is_live_ext: Option<(Obj, MethodId)>,
    is_live: Option<MethodId>,
    is_live_replay: Option<MethodId>,
    is_story: Option<MethodId>,
    is_image_ext: Option<(Obj, MethodId)>,
    is_image: Option<MethodId>,
    is_photo_ext: Option<(Obj, MethodId)>,
    is_photo: Option<MethodId>,
    get_stats: Option<MethodId>,
    get_play: Option<MethodId>,
    get_digg: Option<MethodId>,
    get_share_url: Option<MethodId>,
}

impl BatchIds {
    fn resolve(e: Env, rules: &Filters) -> Self {
        let aweme_cls = e.class(c"com/ss/android/ugc/aweme/feed/model/Aweme");
        let mid =
            |cls: Option<Obj>, name: &CStr, sig: &CStr| cls.and_then(|c| e.method_id(c, name, sig));
        let static_ext = |cls_name: &CStr, name: &CStr| {
            let cls = e.class(cls_name)?;
            match e.static_method_id(cls, name, c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z") {
                Some(m) => Some((cls, m)),
                None => {
                    e.drop_local(cls);
                    None
                }
            }
        };
        let is_live_ext = if rules.live {
            static_ext(
                c"com/ss/android/ugc/aweme/feed/model/AwemeSaaSExtKt",
                c"isLive",
            )
        } else {
            None
        };
        let (is_image_ext, is_photo_ext) = if rules.image {
            let ext_cls = e.class(c"com/ss/android/ugc/aweme/feed/model/AwemeExtKt");
            let img = ext_cls.and_then(|c| {
                e.static_method_id(
                    c,
                    c"isImage",
                    c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z",
                )
                .map(|m| (c, m))
            });
            let photo = ext_cls.and_then(|c| {
                e.static_method_id(
                    c,
                    c"isPhotoMode",
                    c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z",
                )
                .map(|m| (c, m))
            });
            (img, photo)
        } else {
            (None, None)
        };
        let need_counts = rules.views.is_some() || rules.likes.is_some();
        let stats_cls = if need_counts {
            e.class(c"com/ss/android/ugc/aweme/feed/model/AwemeStatistics")
        } else {
            None
        };
        Self {
            aweme_cls,
            follow_aweme: None,
            is_ad: rules.ads.then(|| mid(aweme_cls, c"isAd", c"()Z")).flatten(),
            is_promo: rules
                .ads
                .then(|| mid(aweme_cls, c"isWithPromotionalMusic", c"()Z"))
                .flatten(),
            is_live_ext,
            is_live: (rules.live && is_live_ext.is_none())
                .then(|| mid(aweme_cls, c"isLive", c"()Z"))
                .flatten(),
            is_live_replay: rules
                .live
                .then(|| mid(aweme_cls, c"isLiveReplay", c"()Z"))
                .flatten(),
            is_story: rules
                .story
                .then(|| mid(aweme_cls, c"getIsTikTokStory", c"()Z"))
                .flatten(),
            is_image_ext,
            is_image: (rules.image && is_image_ext.is_none())
                .then(|| mid(aweme_cls, c"isImage", c"()Z"))
                .flatten(),
            is_photo_ext,
            is_photo: (rules.image && is_photo_ext.is_none())
                .then(|| mid(aweme_cls, c"isPhotoMode", c"()Z"))
                .flatten(),
            get_stats: need_counts
                .then(|| {
                    mid(
                        aweme_cls,
                        c"getStatistics",
                        c"()Lcom/ss/android/ugc/aweme/feed/model/AwemeStatistics;",
                    )
                })
                .flatten(),
            get_play: need_counts
                .then(|| mid(stats_cls, c"getPlayCount", c"()J"))
                .flatten(),
            get_digg: need_counts
                .then(|| mid(stats_cls, c"getDiggCount", c"()J"))
                .flatten(),
            get_share_url: rules
                .shop
                .then(|| mid(aweme_cls, c"getShareUrl", c"()Ljava/lang/String;"))
                .flatten(),
        }
    }

    fn flag(&self, e: Env, aweme: Obj, name: &CStr) -> bool {
        match name.to_bytes() {
            b"isAd" => self
                .is_ad
                .and_then(|m| e.call_bool_id(aweme, m, &[]))
                .unwrap_or(false),
            b"isWithPromotionalMusic" => self
                .is_promo
                .and_then(|m| e.call_bool_id(aweme, m, &[]))
                .unwrap_or(false),
            b"isLive" => self
                .is_live_ext
                .and_then(|(c, m)| e.call_static_bool_id(c, m, &[obj(aweme)]))
                .or_else(|| self.is_live.and_then(|m| e.call_bool_id(aweme, m, &[])))
                .unwrap_or(false),
            b"isLiveReplay" => self
                .is_live_replay
                .and_then(|m| e.call_bool_id(aweme, m, &[]))
                .unwrap_or(false),
            b"getIsTikTokStory" => self
                .is_story
                .and_then(|m| e.call_bool_id(aweme, m, &[]))
                .unwrap_or(false),
            b"isImage" => self
                .is_image_ext
                .and_then(|(c, m)| e.call_static_bool_id(c, m, &[obj(aweme)]))
                .or_else(|| self.is_image.and_then(|m| e.call_bool_id(aweme, m, &[])))
                .unwrap_or(false),
            b"isPhotoMode" => self
                .is_photo_ext
                .and_then(|(c, m)| e.call_static_bool_id(c, m, &[obj(aweme)]))
                .or_else(|| self.is_photo.and_then(|m| e.call_bool_id(aweme, m, &[])))
                .unwrap_or(false),
            _ => false,
        }
    }
}

fn filter(e: Env, list: Obj, following: bool) -> Option<()> {
    let rules = RUNTIME.get().map_or_else(
        || Filters {
            ads: true,
            ..Filters::default()
        },
        Runtime::cached_filters,
    );
    if !rules.any_active() {
        return Some(());
    }
    e.frame(32, || {
        let items = e.field(list, c"items", c"Ljava/util/List;").or_else(|| {
            if following {
                e.field(list, c"mItems", c"Ljava/util/List;")
            } else {
                None
            }
        })?;
        let iterator = e.call(items, c"iterator", c"()Ljava/util/Iterator;", &[])?;
        let iter_cls = e.class_of(iterator)?;
        let has_next = e.method_id(iter_cls, c"hasNext", c"()Z")?;
        let next = e.method_id(iter_cls, c"next", c"()Ljava/lang/Object;")?;
        let remove = e.method_id(iter_cls, c"remove", c"()V")?;
        let mut ids = BatchIds::resolve(e, &rules);
        if ids.aweme_cls.is_none() {
            return Some(());
        }
        while e.call_bool_id(iterator, has_next, &[])? {
            e.frame(16, || {
                let item = e.call_nullable_id(iterator, next, &[])?;
                if item.is_null() {
                    return Some(());
                }
                let aweme = if following {
                    if ids.follow_aweme.is_none() {
                        if let Some(cls) = e.class_of(item) {
                            ids.follow_aweme = e.field_id(
                                cls,
                                c"aweme",
                                c"Lcom/ss/android/ugc/aweme/feed/model/Aweme;",
                            );
                        }
                    }
                    let Some(fid) = ids.follow_aweme else {
                        return Some(());
                    };
                    let Some(a) = e.get_obj_field(item, fid) else {
                        return Some(());
                    };
                    a
                } else {
                    item
                };
                if rules.rejects(
                    |name| ids.flag(e, aweme, name),
                    || {
                        let stats = e.call_obj_id(aweme, ids.get_stats?, &[])?;
                        Some((
                            e.call_long_id(stats, ids.get_play?, &[])?,
                            e.call_long_id(stats, ids.get_digg?, &[])?,
                        ))
                    },
                    || e.read(e.call_obj_id(aweme, ids.get_share_url?, &[])?),
                ) {
                    e.call_void_id(iterator, remove, &[])?;
                }
                Some(())
            })?;
        }
        Some(())
    })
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
