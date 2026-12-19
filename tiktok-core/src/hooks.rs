#![allow(non_snake_case)]
use crate::{jni::*, preferences::*, Filters};
use std::{ptr::null_mut, sync::OnceLock};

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

pub(crate) fn hide_settings_key(key: &str) -> bool {
    matches!(
        key,
        "my_wallet"
            | "wallet"
            | "balance"
            | "analytics"
            | "manage_posts"
            | "tiktok_plus_benefits"
            | "tiktok_plus"
            | "join_amplify"
            | "referral_invite_friends"
            | "commercial_content_library"
            | "setting_ads"
            | "ads"
            | "switch_inbox_mode"
            | "creator_tools"
            | "creator_center"
            | "creator_marketplace"
            | "business_suite"
            | "business_account"
            | "business_center"
            | "promote"
    )
}

// TikTok 48.0.4 profile tab type IDs (verified in LX/0NGh;->LIZIZ):
// 0 = public_post (Đã đăng), 2 = like (Tim), 6 = favorite (Lưu).
// All other tabs (10 private, 12 showcase, 14 store, 15 repost, 16 sticker store, etc.) are stripped.
pub(crate) fn keep_profile_tab_id(id: i32) -> bool {
    matches!(id, 0 | 2 | 6)
}

pub(crate) fn keep_profile_tab_name(name: &str) -> bool {
    matches!(
        name,
        "profile_tab_public_post" | "profile_tab_like" | "profile_tab_favorite"
    )
}

// Proportionally expand vertical portrait videos (h/w >= 1.35) to fill the full viewport height.
// Landscape (16:9), square (1:1), and 3:4 videos are left untouched; side crop is capped at 1.38x.
pub(crate) fn expand_portrait_video(w: i32, h: i32, pw: i32, ph: i32) -> Option<(i32, i32)> {
    if w <= 0 || h <= 0 || pw <= 0 || ph <= pw {
        return None;
    }
    let ratio = h as f64 / w as f64;
    if ratio < 1.35 || h >= ph {
        return None;
    }
    let target_w = ((w as f64) * (ph as f64) / (h as f64)).round() as i32;
    let max_w = ((pw as f64) * 1.38).round() as i32;
    if target_w <= max_w {
        Some((target_w.max(pw), ph))
    } else {
        let capped_h = ((h as f64) * (max_w as f64) / (w as f64)).round() as i32;
        (capped_h > h).then_some((max_w, capped_h.min(ph)))
    }
}

// Process-lifetime JNI cache for hot-path full-screen video sizing (avoids repeated FindClass/GetMethodID).
struct AdaptIds {
    view_cls: Obj,
    flp_cls: Option<Obj>,
    rlp_cls: Option<Obj>,
    get_parent: Option<MethodId>,
    get_width: Option<MethodId>,
    get_height: Option<MethodId>,
    get_lp: Option<MethodId>,
    rlp_add_rule: Option<MethodId>,
}
unsafe impl Send for AdaptIds {}
unsafe impl Sync for AdaptIds {}

static ADAPT_IDS: OnceLock<AdaptIds> = OnceLock::new();

fn adapt_ids(e: Env) -> Option<&'static AdaptIds> {
    if let Some(ids) = ADAPT_IDS.get() {
        return Some(ids);
    }
    let global_cls = |name: &CStr| -> Option<Obj> {
        let local = e.class(name)?;
        let global = e.global(local);
        e.drop_local(local);
        global
    };
    let view_cls = global_cls(c"android/view/View")?;
    let flp_cls = global_cls(c"android/widget/FrameLayout$LayoutParams");
    let rlp_cls = global_cls(c"android/widget/RelativeLayout$LayoutParams");
    let resolved = AdaptIds {
        view_cls,
        flp_cls,
        rlp_cls,
        get_parent: e.method_id(view_cls, c"getParent", c"()Landroid/view/ViewParent;"),
        get_width: e.method_id(view_cls, c"getWidth", c"()I"),
        get_height: e.method_id(view_cls, c"getHeight", c"()I"),
        get_lp: e.method_id(
            view_cls,
            c"getLayoutParams",
            c"()Landroid/view/ViewGroup$LayoutParams;",
        ),
        rlp_add_rule: rlp_cls.and_then(|c| e.method_id(c, c"addRule", c"(I)V")),
    };
    if let Err(dup) = ADAPT_IDS.set(resolved) {
        e.drop_global(dup.view_cls);
        if let Some(c) = dup.flp_cls {
            e.drop_global(c);
        }
        if let Some(c) = dup.rlp_cls {
            e.drop_global(c);
        }
    }
    ADAPT_IDS.get()
}

#[no_mangle]
extern "system" fn Java_rust_H_adaptVideo(e: Env, _: Obj, view: Obj, result: Obj) {
    if result.is_null() || view.is_null() || RUNTIME.get().is_some_and(|r| !r.config.ui) {
        return;
    }
    let _ = e.frame(16, || {
        // Keep newly bound VideoViewCell overlays aligned with current collapsed/expanded dock state.
        crate::dock::sync_cell_shift(e, view);
        if RUNTIME.get().is_some_and(|r| !r.full_video()) {
            return Some(());
        }

        let ids = adapt_ids(e)?;
        let w = e.int_field(result, c"width")?;
        let h = e.int_field(result, c"height")?;
        let mut pw = 0;
        let mut ph = 0;
        if let Some(parent) = ids.get_parent.and_then(|m| e.call_obj_id(view, m, &[])) {
            if e.instance_of(parent, ids.view_cls) {
                pw = ids
                    .get_width
                    .and_then(|m| e.call_int_id(parent, m, &[]))
                    .unwrap_or(0);
                ph = ids
                    .get_height
                    .and_then(|m| e.call_int_id(parent, m, &[]))
                    .unwrap_or(0);
            }
            e.drop_local(parent);
        }
        if pw <= 0 || ph <= 0 {
            if let Some(res) = e.call(
                view,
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
                    pw = e.int_field(dm, c"widthPixels").unwrap_or(0);
                    ph = e.int_field(dm, c"heightPixels").unwrap_or(0);
                    e.drop_local(dm);
                }
                e.drop_local(res);
            }
        }
        let mut final_w = w;
        if let Some((new_w, new_h)) = expand_portrait_video(w, h, pw, ph) {
            final_w = new_w;
            e.set_int_field(result, c"width", new_w);
            e.set_int_field(result, c"height", new_h);
            if let Some(zero) = e.static_obj(
                c"java/lang/Float",
                c"valueOf",
                c"(F)Ljava/lang/Float;",
                &[float(0.0)],
            ) {
                e.set_obj_field(result, c"translateX", c"Ljava/lang/Float;", zero);
                e.set_obj_field(result, c"translateY", c"Ljava/lang/Float;", zero);
                e.drop_local(zero);
            }
        }
        // Keep over-wide center-cropped video/cover views symmetrically centered inside their parent.
        if final_w > pw && pw > 0 {
            if let Some(lp) = ids.get_lp.and_then(|m| e.call_obj_id(view, m, &[])) {
                if ids.flp_cls.is_some_and(|c| e.instance_of(lp, c)) {
                    e.set_int_field(lp, c"gravity", 17);
                }
                if let (Some(c), Some(add_rule)) = (ids.rlp_cls, ids.rlp_add_rule) {
                    if e.instance_of(lp, c) {
                        let _ = e.call_void_id(lp, add_rule, &[int(13)]);
                    }
                }
                e.drop_local(lp);
            }
        }
        Some(())
    });
}

fn filter_list_by(e: Env, list: Obj, mut remove_item: impl FnMut(Env, Obj) -> bool) -> Option<()> {
    if list.is_null() {
        return Some(());
    }
    e.frame(16, || {
        let iter = e.call(list, c"iterator", c"()Ljava/util/Iterator;", &[])?;
        let iter_cls = e.class_of(iter)?;
        let has_next = e.method_id(iter_cls, c"hasNext", c"()Z")?;
        let next = e.method_id(iter_cls, c"next", c"()Ljava/lang/Object;")?;
        let remove = e.method_id(iter_cls, c"remove", c"()V")?;
        e.drop_local(iter_cls);
        while e.call_bool_id(iter, has_next, &[])? {
            let _ = e.frame(8, || {
                let item = e.call_nullable_id(iter, next, &[])?;
                if !item.is_null() && remove_item(e, item) {
                    let _ = e.call_void_id(iter, remove, &[]);
                }
                Some(())
            });
        }
        Some(())
    })
}

#[no_mangle]
extern "system" fn Java_rust_H_settingsList(e: Env, _: Obj, list: Obj) {
    let _ = filter_list_by(e, list, |e, item| {
        e.call(item, c"getKey", c"()Ljava/lang/String;", &[])
            .and_then(|s| e.read(s))
            .is_some_and(|k| hide_settings_key(&k))
    });
}

#[no_mangle]
extern "system" fn Java_rust_H_profileTabs(e: Env, _: Obj, list: Obj) {
    let _ = e.frame(8, || {
        let int_cls = e.class(c"java/lang/Integer");
        let int_val = int_cls.and_then(|c| e.method_id(c, c"intValue", c"()I"));
        let _ = filter_list_by(e, list, |e, item| {
            if let (Some(cls), Some(mid)) = (int_cls, int_val) {
                if e.instance_of(item, cls) {
                    return e
                        .call_int_id(item, mid, &[])
                        .is_some_and(|id| !keep_profile_tab_id(id));
                }
            }
            let name = e
                .field(item, c"componentName", c"Ljava/lang/String;")
                .or_else(|| e.field(item, c"componentId", c"Ljava/lang/String;"))
                .and_then(|s| e.read(s));
            name.is_some_and(|n| !keep_profile_tab_name(&n))
        });
        if let Some(cls) = int_cls {
            e.drop_local(cls);
        }
        Some(())
    });
}

// Process-lifetime JNI method/class cache for hot-path feed filtering.
// All jclass entries are GlobalRefs; jmethodIDs are process-constant in ART.
struct FeedIds {
    list_iterator: Option<MethodId>,
    iter_has_next: Option<MethodId>,
    iter_next: Option<MethodId>,
    iter_remove: Option<MethodId>,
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
    get_desc: Option<MethodId>,
    get_video: Option<MethodId>,
    get_duration: Option<MethodId>,
}
unsafe impl Send for FeedIds {}
unsafe impl Sync for FeedIds {}

static FEED_IDS: OnceLock<FeedIds> = OnceLock::new();

impl FeedIds {
    fn resolve(e: Env) -> Option<Self> {
        let aweme_cls = e.class(c"com/ss/android/ugc/aweme/feed/model/Aweme")?;
        let mid = |cls: Obj, name: &CStr, sig: &CStr| e.method_id(cls, name, sig);
        let global_ext = |cls_name: &CStr| -> Option<Obj> {
            let local = e.class(cls_name)?;
            let global = e.global(local);
            e.drop_local(local);
            global
        };
        let is_live_ext =
            global_ext(c"com/ss/android/ugc/aweme/feed/model/AwemeSaaSExtKt").and_then(|c| match e
                .static_method_id(
                    c,
                    c"isLive",
                    c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z",
                ) {
                Some(m) => Some((c, m)),
                None => {
                    e.drop_global(c);
                    None
                }
            });
        let ext_cls = global_ext(c"com/ss/android/ugc/aweme/feed/model/AwemeExtKt");
        let is_image_ext = ext_cls.and_then(|c| {
            e.static_method_id(
                c,
                c"isImage",
                c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z",
            )
            .map(|m| (c, m))
        });
        let is_photo_ext = ext_cls.and_then(|c| {
            e.static_method_id(
                c,
                c"isPhotoMode",
                c"(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)Z",
            )
            .map(|m| (c, m))
        });
        if is_image_ext.is_none() && is_photo_ext.is_none() {
            if let Some(c) = ext_cls {
                e.drop_global(c);
            }
        }
        let list_cls = e.class(c"java/util/List");
        let iter_cls = e.class(c"java/util/Iterator");
        let stats_cls = e.class(c"com/ss/android/ugc/aweme/feed/model/AwemeStatistics");
        let video_cls = e.class(c"com/ss/android/ugc/aweme/feed/model/Video");
        let ids = Self {
            list_iterator: list_cls.and_then(|c| mid(c, c"iterator", c"()Ljava/util/Iterator;")),
            iter_has_next: iter_cls.and_then(|c| mid(c, c"hasNext", c"()Z")),
            iter_next: iter_cls.and_then(|c| mid(c, c"next", c"()Ljava/lang/Object;")),
            iter_remove: iter_cls.and_then(|c| mid(c, c"remove", c"()V")),
            is_ad: mid(aweme_cls, c"isAd", c"()Z"),
            is_promo: mid(aweme_cls, c"isWithPromotionalMusic", c"()Z"),
            is_live_ext,
            is_live: is_live_ext
                .is_none()
                .then(|| mid(aweme_cls, c"isLive", c"()Z"))
                .flatten(),
            is_live_replay: mid(aweme_cls, c"isLiveReplay", c"()Z"),
            is_story: mid(aweme_cls, c"getIsTikTokStory", c"()Z"),
            is_image_ext,
            is_image: is_image_ext
                .is_none()
                .then(|| mid(aweme_cls, c"isImage", c"()Z"))
                .flatten(),
            is_photo_ext,
            is_photo: is_photo_ext
                .is_none()
                .then(|| mid(aweme_cls, c"isPhotoMode", c"()Z"))
                .flatten(),
            get_stats: mid(
                aweme_cls,
                c"getStatistics",
                c"()Lcom/ss/android/ugc/aweme/feed/model/AwemeStatistics;",
            ),
            get_play: stats_cls.and_then(|c| mid(c, c"getPlayCount", c"()J")),
            get_digg: stats_cls.and_then(|c| mid(c, c"getDiggCount", c"()J")),
            get_share_url: mid(aweme_cls, c"getShareUrl", c"()Ljava/lang/String;"),
            get_desc: mid(aweme_cls, c"getDesc", c"()Ljava/lang/String;"),
            get_video: mid(
                aweme_cls,
                c"getVideo",
                c"()Lcom/ss/android/ugc/aweme/feed/model/Video;",
            ),
            get_duration: video_cls.and_then(|c| mid(c, c"getDuration", c"()I")),
        };
        for c in [list_cls, iter_cls, stats_cls, video_cls]
            .into_iter()
            .flatten()
        {
            e.drop_local(c);
        }
        e.drop_local(aweme_cls);
        Some(ids)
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

fn feed_ids(e: Env) -> Option<&'static FeedIds> {
    if let Some(ids) = FEED_IDS.get() {
        return Some(ids);
    }
    let resolved = FeedIds::resolve(e)?;
    if let Err(unused) = FEED_IDS.set(resolved) {
        // Rare concurrent first-load race: release duplicate global refs.
        if let Some((c, _)) = unused.is_live_ext {
            e.drop_global(c);
        }
        if let Some((c, _)) = unused.is_image_ext.or(unused.is_photo_ext) {
            e.drop_global(c);
        }
    }
    FEED_IDS.get()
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
    e.frame(24, || {
        let ids = feed_ids(e)?;
        let items = e.field(list, c"items", c"Ljava/util/List;").or_else(|| {
            if following {
                e.field(list, c"mItems", c"Ljava/util/List;")
            } else {
                None
            }
        })?;
        let iterator = e.call_obj_id(items, ids.list_iterator?, &[])?;
        let has_next = ids.iter_has_next?;
        let next = ids.iter_next?;
        let remove = ids.iter_remove?;
        let mut follow_aweme: Option<FieldId> = None;
        while e.call_bool_id(iterator, has_next, &[])? {
            e.frame(16, || {
                let item = e.call_nullable_id(iterator, next, &[])?;
                if item.is_null() {
                    return Some(());
                }
                let aweme = if following {
                    if follow_aweme.is_none() {
                        if let Some(cls) = e.class_of(item) {
                            follow_aweme = e.field_id(
                                cls,
                                c"aweme",
                                c"Lcom/ss/android/ugc/aweme/feed/model/Aweme;",
                            );
                        }
                    }
                    let Some(fid) = follow_aweme else {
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
                    || {
                        let video = e.call_obj_id(aweme, ids.get_video?, &[])?;
                        let ms = e.call_int_id(video, ids.get_duration?, &[])?;
                        (ms > 0).then_some(i64::from(ms) / 1000)
                    },
                    || e.read(e.call_obj_id(aweme, ids.get_desc?, &[])?),
                ) {
                    e.call_void_id(iterator, remove, &[])?;
                }
                Some(())
            })?;
        }
        Some(())
    })
}

const GMS_PKG: &str = "app.revanced.android.gms";
const GMS_SIGN_IN: &str = "com.google.android.gms.auth.GOOGLE_SIGN_IN";

pub(crate) fn rewrite_gms_action(action: &str) -> Option<String> {
    action
        .strip_prefix("com.google.android.gms.")
        .map(|suffix| format!("{GMS_PKG}.{suffix}"))
}

fn resolve_gms_intent(e: Env, manager: Obj, intent: Obj) -> bool {
    if e.call(
        intent,
        c"resolveActivity",
        c"(Landroid/content/pm/PackageManager;)Landroid/content/ComponentName;",
        &[obj(manager)],
    )
    .is_some()
    {
        return true;
    }
    // ReVanced GmsCore renames com.google.android.gms.* actions to app.revanced.android.gms.*.
    let Some(rewritten) = e
        .call(intent, c"getAction", c"()Ljava/lang/String;", &[])
        .and_then(|s| e.read(s))
        .and_then(|a| rewrite_gms_action(&a))
    else {
        return false;
    };
    let Some(arg) = e.string(&rewritten) else {
        return false;
    };
    if e.call(
        intent,
        c"setAction",
        c"(Ljava/lang/String;)Landroid/content/Intent;",
        &[arg],
    )
    .is_none()
    {
        return false;
    }
    e.call(
        intent,
        c"resolveActivity",
        c"(Landroid/content/pm/PackageManager;)Landroid/content/ComponentName;",
        &[obj(manager)],
    )
    .is_some()
}

#[no_mangle]
extern "system" fn Java_rust_H_hasGms(e: Env, _: Obj) -> bool {
    let mut found = false;
    let _ = e.frame(16, || {
        let app = RUNTIME.get()?.app;
        let manager = e.call(
            app,
            c"getPackageManager",
            c"()Landroid/content/pm/PackageManager;",
            &[],
        )?;
        let intent = e.construct(
            c"android/content/Intent",
            c"(Ljava/lang/String;)V",
            &[e.string(GMS_SIGN_IN)?],
        )?;
        e.call(
            intent,
            c"setPackage",
            c"(Ljava/lang/String;)Landroid/content/Intent;",
            &[e.string(GMS_PKG)?],
        )?;
        found = resolve_gms_intent(e, manager, intent);
        Some(())
    });
    found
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
        &[e.string(GMS_PKG)?],
    )?;
    let manager = e.call(
        app,
        c"getPackageManager",
        c"()Landroid/content/pm/PackageManager;",
        &[],
    )?;
    if !resolve_gms_intent(e, manager, copy) {
        return None;
    }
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
