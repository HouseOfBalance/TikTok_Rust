use crate::{jni::*, parse_keywords, parse_range, valid_path, Config, Filters, SpenAction};
use std::ptr::null_mut;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed},
    OnceLock, RwLock,
};

pub const PATH: &str = "down_path";
pub const DEFAULT_PATH: &str = "DCIM/TikTok";
pub const WATERMARK: &str = "down_watermark";
pub const SHARE: &str = "revanced_sanitize_sharing_links";
pub const SPEN: &str = "spen_controls";
pub const SPEN_1X: &str = "spen_1x";
pub const SPEN_2X: &str = "spen_2x";
pub const SPEN_HOLD: &str = "spen_hold";
pub const AUTO_SCROLL: &str = "auto_scroll";
pub const AUTO_SCROLL_SEC: &str = "auto_scroll_sec";
pub const DEFAULT_AUTO_SCROLL_SEC: u32 = 0; // 0 = smart auto-scroll when video finishes
pub const UI_FULL_VIDEO: &str = "ui_full_video";
pub const UI_AUTO_HIDE_DOCK: &str = "ui_auto_hide_dock";
pub const UI_BOTTOM_LIFT: &str = "ui_bottom_lift";
pub const DEFAULT_BOTTOM_LIFT: u32 = 17;
pub const UI_GLASS_STYLE: &str = "ui_glass_style";
pub const KEYWORDS: &str = "filter_keywords";
pub const DURATION: &str = "min_max_duration";
pub const VIEWS: &str = "min_max_views";
pub const LIKES: &str = "min_max_likes";
pub const ALL: &str = "0-9223372036854775807";
const SPEED: &str = "REMEMBERED_SPEED";

struct Cached {
    filters: Filters,
    path: String,
}

pub struct Runtime {
    pub app: Obj,
    prefs: Obj,
    pub config: Config,
    speed: AtomicU32,
    watermark: AtomicBool,
    share: AtomicBool,
    spen: AtomicBool,
    auto_scroll: AtomicBool,
    auto_scroll_sec: AtomicU32,
    spen_1x: AtomicU8,
    spen_2x: AtomicU8,
    spen_hold: AtomicU8,
    full_video: AtomicBool,
    auto_hide_dock: AtomicBool,
    bottom_lift: AtomicU32,
    glass_style: AtomicU8,
    cached: RwLock<Cached>,
}

struct SharedObj(Obj);
unsafe impl Send for SharedObj {}
unsafe impl Sync for SharedObj {}

static SHARED_RUNNABLE: OnceLock<SharedObj> = OnceLock::new();

// Process-lifetime single `rust/H` Runnable instance reused by postDelayed (zero per-frame allocs).
pub(crate) fn shared_runnable(e: Env) -> Option<Obj> {
    if let Some(r) = SHARED_RUNNABLE.get() {
        return Some(r.0);
    }
    let local = e.construct(c"rust/H", c"()V", &[])?;
    let global = e.global(local);
    e.drop_local(local);
    let global = global?;
    if let Err(dup) = SHARED_RUNNABLE.set(SharedObj(global)) {
        e.drop_global(dup.0);
    }
    Some(SHARED_RUNNABLE.get()?.0)
}

// Only process-lifetime global references to the application and its thread-safe
// SharedPreferences cross threads. Each hook uses its own JNIEnv.
unsafe impl Sync for Runtime {}
unsafe impl Send for Runtime {}
pub static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn config(e: Env, app: Obj) -> Option<Config> {
    let assets = e.call(
        app,
        c"getAssets",
        c"()Landroid/content/res/AssetManager;",
        &[],
    )?;
    let stream = e.call(
        assets,
        c"open",
        c"(Ljava/lang/String;)Ljava/io/InputStream;",
        &[e.string("rust.cfg")?],
    )?;
    let data = e.read_stream(stream, 256);
    e.void(stream, c"close", c"()V", &[]);
    Some(Config::parse(&data?))
}

pub fn setup(e: Env, context: Obj) -> Option<()> {
    if RUNTIME.get().is_some() {
        return Some(());
    }
    let app = e.call(
        context,
        c"getApplicationContext",
        c"()Landroid/content/Context;",
        &[],
    )?;
    let prefs = e.call(
        app,
        c"getSharedPreferences",
        c"(Ljava/lang/String;I)Landroid/content/SharedPreferences;",
        &[e.string("revanced_prefs")?, int(0)],
    )?;
    let config = config(e, app)?;
    let app = e.global(app)?;
    let Some(prefs) = e.global(prefs) else {
        e.drop_global(app);
        return None;
    };
    let runtime = Runtime {
        app,
        prefs,
        config,
        speed: AtomicU32::new(1f32.to_bits()),
        watermark: AtomicBool::new(true),
        share: AtomicBool::new(true),
        spen: AtomicBool::new(true),
        auto_scroll: AtomicBool::new(false),
        auto_scroll_sec: AtomicU32::new(DEFAULT_AUTO_SCROLL_SEC),
        spen_1x: AtomicU8::new(SpenAction::Next.as_u8()),
        spen_2x: AtomicU8::new(SpenAction::Prev.as_u8()),
        spen_hold: AtomicU8::new(SpenAction::Profile.as_u8()),
        full_video: AtomicBool::new(true),
        auto_hide_dock: AtomicBool::new(false),
        bottom_lift: AtomicU32::new(DEFAULT_BOTTOM_LIFT),
        glass_style: AtomicU8::new(0),
        cached: RwLock::new(Cached {
            filters: Filters {
                ads: true,
                ..Filters::default()
            },
            path: DEFAULT_PATH.into(),
        }),
    };
    runtime.refresh(e);
    // ReVanced stores floats as strings. Use the platform converter to avoid
    // pulling the float formatting and parsing routines into the ABI build.
    let speed = runtime
        .read(e, SPEED)
        .and_then(|s| e.construct(c"java/lang/Float", c"(Ljava/lang/String;)V", &[obj(s)]))
        .and_then(|f| e.float(f, c"floatValue", c"()F", &[]))
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0);
    runtime.speed.store(speed.to_bits(), Relaxed);
    if RUNTIME.set(runtime).is_err() {
        e.drop_global(app);
        e.drop_global(prefs);
    }
    Some(())
}

impl Runtime {
    // Load preferences into memory once at startup and after settings changes,
    // avoiding SharedPreferences JNI calls on every feed batch, share, or event.
    pub fn refresh(&self, e: Env) {
        self.watermark
            .store(self.toggle(e, WATERMARK, true), Relaxed);
        self.share.store(self.toggle(e, SHARE, true), Relaxed);
        self.spen.store(self.toggle(e, SPEN, true), Relaxed);
        self.auto_scroll
            .store(self.toggle(e, AUTO_SCROLL, false), Relaxed);
        let sec = self
            .int_pref(e, AUTO_SCROLL_SEC, DEFAULT_AUTO_SCROLL_SEC as i32)
            .clamp(0, 600) as u32;
        self.auto_scroll_sec.store(sec, Relaxed);
        self.spen_1x.store(
            self.int_pref(e, SPEN_1X, i32::from(SpenAction::Next.as_u8())) as u8,
            Relaxed,
        );
        self.spen_2x.store(
            self.int_pref(e, SPEN_2X, i32::from(SpenAction::Prev.as_u8())) as u8,
            Relaxed,
        );
        self.spen_hold.store(
            self.int_pref(e, SPEN_HOLD, i32::from(SpenAction::Profile.as_u8())) as u8,
            Relaxed,
        );
        self.full_video
            .store(self.toggle(e, UI_FULL_VIDEO, true), Relaxed);
        self.auto_hide_dock
            .store(self.toggle(e, UI_AUTO_HIDE_DOCK, false), Relaxed);
        let lift = self
            .int_pref(e, UI_BOTTOM_LIFT, DEFAULT_BOTTOM_LIFT as i32)
            .clamp(0, 40) as u32;
        self.bottom_lift.store(lift, Relaxed);
        let style = self.int_pref(e, UI_GLASS_STYLE, 0).clamp(0, 2) as u8;
        self.glass_style.store(style, Relaxed);
        let filters = self.read_filters(e);
        let path = self.read_path(e);
        if let Ok(mut cached) = self.cached.write() {
            cached.filters = filters;
            cached.path = path;
        }
    }

    pub fn watermark(&self) -> bool {
        self.watermark.load(Relaxed)
    }

    pub fn share(&self) -> bool {
        self.share.load(Relaxed)
    }

    pub fn spen(&self) -> bool {
        self.spen.load(Relaxed)
    }

    pub fn auto_scroll(&self) -> bool {
        self.auto_scroll.load(Relaxed)
    }

    pub fn auto_scroll_sec(&self) -> u32 {
        self.auto_scroll_sec.load(Relaxed)
    }

    pub fn spen_1x(&self) -> SpenAction {
        SpenAction::from_u8(self.spen_1x.load(Relaxed))
    }

    pub fn spen_2x(&self) -> SpenAction {
        SpenAction::from_u8(self.spen_2x.load(Relaxed))
    }

    pub fn spen_hold(&self) -> SpenAction {
        SpenAction::from_u8(self.spen_hold.load(Relaxed))
    }

    pub fn full_video(&self) -> bool {
        self.full_video.load(Relaxed)
    }

    pub fn auto_hide_dock(&self) -> bool {
        self.auto_hide_dock.load(Relaxed)
    }

    pub fn bottom_lift(&self) -> u32 {
        self.bottom_lift.load(Relaxed)
    }

    pub fn glass_style(&self) -> u8 {
        self.glass_style.load(Relaxed)
    }

    pub fn cached_filters(&self) -> Filters {
        self.cached
            .read()
            .map(|c| c.filters.clone())
            .unwrap_or_else(|_| Filters {
                ads: true,
                ..Filters::default()
            })
    }

    pub fn cached_path(&self) -> String {
        self.cached
            .read()
            .map(|c| c.path.clone())
            .unwrap_or_else(|_| DEFAULT_PATH.into())
    }

    pub fn toggle(&self, e: Env, key: &str, default: bool) -> bool {
        e.string(key)
            .and_then(|k| {
                e.bool(
                    self.prefs,
                    c"getBoolean",
                    c"(Ljava/lang/String;Z)Z",
                    &[k, boolean(default)],
                )
            })
            .unwrap_or(default)
    }

    fn int_pref(&self, e: Env, key: &str, default: i32) -> i32 {
        e.string(key)
            .and_then(|k| {
                e.int(
                    self.prefs,
                    c"getInt",
                    c"(Ljava/lang/String;I)I",
                    &[k, int(default)],
                )
            })
            .unwrap_or(default)
    }

    pub fn set_toggle(&self, e: Env, key: &str, value: bool) -> Option<()> {
        let editor = self.edit(e)?;
        editor.toggle(key, value)?;
        editor.apply()?;
        self.refresh(e);
        Some(())
    }

    pub fn set_auto_scroll(&self, e: Env, value: bool) -> Option<()> {
        self.set_toggle(e, AUTO_SCROLL, value)
    }

    pub fn set_auto_scroll_sec(&self, e: Env, secs: u32) -> Option<()> {
        let clamped = if secs == 0 { 0 } else { secs.clamp(3, 600) };
        let editor = self.edit(e)?;
        editor.int(AUTO_SCROLL_SEC, clamped as i32)?;
        editor.apply()?;
        self.auto_scroll_sec.store(clamped, Relaxed);
        Some(())
    }

    pub fn set_bottom_lift(&self, e: Env, lift_dp: u32) -> Option<()> {
        let clamped = lift_dp.clamp(0, 40);
        let editor = self.edit(e)?;
        editor.int(UI_BOTTOM_LIFT, clamped as i32)?;
        editor.apply()?;
        self.bottom_lift.store(clamped, Relaxed);
        Some(())
    }

    pub fn set_glass_style(&self, e: Env, style: u8) -> Option<()> {
        let clamped = style.min(2);
        let editor = self.edit(e)?;
        editor.int(UI_GLASS_STYLE, i32::from(clamped))?;
        editor.apply()?;
        self.glass_style.store(clamped, Relaxed);
        Some(())
    }

    pub fn set_spen_action(&self, e: Env, key: &str, action: SpenAction) -> Option<()> {
        let editor = self.edit(e)?;
        editor.int(key, i32::from(action.as_u8()))?;
        editor.apply()?;
        let val = action.as_u8();
        match key {
            SPEN_1X => self.spen_1x.store(val, Relaxed),
            SPEN_2X => self.spen_2x.store(val, Relaxed),
            SPEN_HOLD => self.spen_hold.store(val, Relaxed),
            _ => {}
        }
        Some(())
    }

    fn read(&self, e: Env, key: &str) -> Option<Obj> {
        e.call(
            self.prefs,
            c"getString",
            c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[e.string(key)?, obj(null_mut())],
        )
    }

    pub fn text(&self, e: Env, key: &str) -> Option<String> {
        e.read(self.read(e, key)?)
    }

    pub fn read_path(&self, e: Env) -> String {
        self.text(e, PATH)
            .filter(|s| valid_path(s))
            .unwrap_or_else(|| DEFAULT_PATH.into())
    }

    fn read_filters(&self, e: Env) -> Filters {
        let range = |key| {
            self.text(e, key)
                .filter(|s| s != ALL)
                .and_then(|s| parse_range(&s))
        };
        Filters {
            ads: self.toggle(e, "remove_ads", true),
            live: self.toggle(e, "hide_live", false),
            image: self.toggle(e, "hide_image", false),
            story: self.toggle(e, "hide_story", false),
            shop: self.toggle(e, "hide_shop", false),
            views: range(VIEWS),
            likes: range(LIKES),
            duration: range(DURATION),
            keywords: self
                .text(e, KEYWORDS)
                .map(|s| parse_keywords(&s))
                .unwrap_or_default(),
        }
    }

    pub fn edit(&self, e: Env) -> Option<Editor> {
        e.call(
            self.prefs,
            c"edit",
            c"()Landroid/content/SharedPreferences$Editor;",
            &[],
        )
        .map(|editor| Editor(e, editor))
    }

    pub fn speed(&self) -> f32 {
        f32::from_bits(self.speed.load(Relaxed))
    }

    pub fn set_speed(&self, e: Env, speed: f32) -> Option<()> {
        if !speed.is_finite() || speed <= 0.0 || self.speed() == speed {
            return None;
        }
        let float = e.construct(c"java/lang/Float", c"(F)V", &[Arg { f: speed }])?;
        let text = e.call(float, c"toString", c"()Ljava/lang/String;", &[])?;
        let editor = self.edit(e)?;
        editor.string(SPEED, text)?;
        editor.apply()?;
        self.speed.store(speed.to_bits(), Relaxed);
        Some(())
    }
}

pub struct Editor(Env, Obj);

impl Editor {
    pub fn toggle(&self, key: &str, value: bool) -> Option<()> {
        self.0.call(
            self.1,
            c"putBoolean",
            c"(Ljava/lang/String;Z)Landroid/content/SharedPreferences$Editor;",
            &[self.0.string(key)?, boolean(value)],
        )?;
        Some(())
    }

    pub fn int(&self, key: &str, value: i32) -> Option<()> {
        self.0.call(
            self.1,
            c"putInt",
            c"(Ljava/lang/String;I)Landroid/content/SharedPreferences$Editor;",
            &[self.0.string(key)?, int(value)],
        )?;
        Some(())
    }

    pub fn string(&self, key: &str, value: Obj) -> Option<()> {
        self.0.call(
            self.1,
            c"putString",
            c"(Ljava/lang/String;Ljava/lang/String;)Landroid/content/SharedPreferences$Editor;",
            &[self.0.string(key)?, obj(value)],
        )?;
        Some(())
    }

    pub fn apply(&self) -> Option<()> {
        self.0.void(self.1, c"apply", c"()V", &[])
    }
}
