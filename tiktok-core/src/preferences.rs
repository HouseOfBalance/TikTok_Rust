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
pub const DEBUG: &str = "revanced_debug";
pub const VIEWS: &str = "min_max_views";
pub const LIKES: &str = "min_max_likes";
pub const ALL: &str = "0-9223372036854775807";
pub const SIM: &str = "simspoof";
const SPEED: &str = "REMEMBERED_SPEED";
const CLEAR: &str = "clear_display";

pub struct Runtime {
    pub app: Obj,
    prefs: Obj,
    pub config: Config,
    speed: AtomicU32,
    clear: AtomicBool,
    sim: RwLock<Option<[String; 3]>>,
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
    let mut data = String::new();
    let result = loop {
        match e.int(stream, c"read", c"()I", &[]) {
            Some(-1) => break Some(Config::parse(&data)),
            Some(n @ 0..=127) if data.len() < 512 => data.push(n as u8 as char),
            _ => break None,
        }
    };
    e.void(stream, c"close", c"()V", &[]);
    result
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
        clear: AtomicBool::new(false),
        sim: RwLock::new(None),
    };
    runtime.refresh_sim(e);
    runtime
        .clear
        .store(runtime.toggle(e, CLEAR, false), Relaxed);
    // ReVanced stores floats as strings. Use the platform converter to avoid
    // pulling the float formatting and parsing routines into both ABI builds.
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
    // Telephony hooks can run on worker threads. Publish the validated set as
    // one snapshot after setup and after saving, with no preferences calls here.
    pub fn sim_value(&self, e: Env, index: usize) -> Option<Obj> {
        let snapshot = self.sim.read().ok()?;
        e.text(snapshot.as_ref()?.get(index)?)
    }

    pub fn refresh_sim(&self, e: Env) {
        if self.config.sim.is_none() {
            return;
        }
        let sim = self
            .config
            .sim_settings(self.toggle(e, SIM, true), |k| self.text(e, k));
        if let Ok(mut snapshot) = self.sim.write() {
            *snapshot = sim;
        }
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

    pub fn path(&self, e: Env) -> String {
        self.text(e, PATH)
            .filter(|s| valid_path(s))
            .unwrap_or_else(|| DEFAULT_PATH.into())
    }

    pub fn filters(&self, e: Env) -> Filters {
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
    pub fn clear(&self) -> bool {
        self.clear.load(Relaxed)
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

    pub fn set_clear(&self, e: Env, value: bool) -> Option<()> {
        if self.clear() == value {
            return None;
        }
        let editor = self.edit(e)?;
        editor.toggle(CLEAR, value)?;
        editor.apply()?;
        self.clear.store(value, Relaxed);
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
