use crate::{jni::*, parse_range, valid_path, Config, Filters};
use std::ptr::null_mut;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    OnceLock, RwLock,
};

pub const PATH: &str = "down_path";
pub const DEFAULT_PATH: &str = "DCIM/TikTok";
pub const WATERMARK: &str = "down_watermark";
pub const SHARE: &str = "revanced_sanitize_sharing_links";
pub const SPEN: &str = "spen_controls";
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
    cached: RwLock<Cached>,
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
    // Load preferences into memory once at startup and after clicking Save,
    // avoiding SharedPreferences JNI calls on every feed batch, share, or download.
    pub fn refresh(&self, e: Env) {
        self.watermark
            .store(self.toggle(e, WATERMARK, true), Relaxed);
        self.share.store(self.toggle(e, SHARE, true), Relaxed);
        self.spen.store(self.toggle(e, SPEN, true), Relaxed);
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

    pub fn cached_filters(&self) -> Filters {
        self.cached.read().map(|c| c.filters).unwrap_or(Filters {
            ads: true,
            ..Filters {
                ads: false,
                live: false,
                story: false,
                image: false,
                shop: false,
                views: None,
                likes: None,
            }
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
