//! Match the TikTok patch set against decoded instructions, never raw byte patterns.
use crate::dex::{Dex, Edit, Method};
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};

const FEED_API: &str = "Lcom/ss/android/ugc/aweme/feed/api/FeedApi;";
const FEED: &str = "Lcom/ss/android/ugc/aweme/feed/model/FeedItemList;";
const FOLLOW: &str = "Lcom/ss/android/ugc/aweme/follow/presenter/FollowFeedList;";
const AWEME: &str = "Lcom/ss/android/ugc/aweme/feed/model/Aweme;";
const STRING: &str = "Ljava/lang/String;";
const CONTEXT: &str = "Landroid/content/Context;";
const PANEL: &str = "Lcom/ss/android/ugc/aweme/feed/panel/BaseListFragmentPanel;";
const GOOGLE: &str = "Lcom/bytedance/lobby/google/GoogleAuth;";
const INTENT: &str = "Landroid/content/Intent;";
const VIEW: &str = "Landroid/view/View;";
const PUT:&str="Landroid/content/Intent;->putExtra(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;";

const GROUPS: &[(&str, &[&str])] = &[
    ("feed", &["service", "feed1", "feed2", "follow"]),
    (
        "downloads",
        &["getCode", "getShowType", "getTranscode", "path"],
    ),
    ("login", &["enableForcedLogin", "shouldShowForcedLogin"]),
    ("google", &["available", "redirect"]),
    ("speed", &["speed", "renderSpeed", "speedAvailable"]),
    ("share", &["sanitize"]),
    ("sim", &["country", "operator"]),
    ("settings", &["wrap", "init"]),
    ("clear", &["clear", "renderClear"]),
    ("seekbar", &["showSeek", "setSeek"]),
];

pub struct Plan {
    groups: BTreeSet<&'static str>,
    hits: BTreeMap<&'static str, usize>,
    event: Option<String>,
    speeds: Option<[String; 2]>,
    one_tap: bool,
}

fn feed_target(m: &Method) -> Option<(&'static str, &'static str)> {
    match (m.name, m.ret) {
        ("fetchFeedList", FEED) if m.class.ends_with("/FeedApiService;") => {
            Some(("service", "feed"))
        }
        ("LIZ", FEED) if m.class == FEED_API => Some(("feed1", "feed")),
        ("LIZIZ", FEED) if m.class == FEED_API => Some(("feed2", "feed")),
        ("LIZ", FOLLOW) if m.access & 1 != 0 && m.params.len() >= 20 => Some(("follow", "follow")),
        _ => None,
    }
}

fn early(m: &Method, n: u16) -> Result<Edit> {
    let code = match m.ret {
        "V" if n == 0 => vec![0xe],
        "I" | "Z" if m.regs > 0 => vec![0x12 | (n << 12), 0xf],
        _ => bail!("unexpected return type on {}->{}", m.class, m.name),
    };
    Ok(Edit::replace(m.id, 0, m.code.len(), code))
}

fn hook(sig: &str) -> String {
    format!("Lrust/H;->{sig}")
}

fn one(m: &Method, pc: usize, reg: u16, sig: &str, result: bool) -> Edit {
    let mut words = vec![0x0177, 0, reg]; // invoke-static/range
    if result {
        words.push(0x0c | (reg << 8));
    }
    Edit::insert(m.id, pc, words).method(1, hook(sig))
}

impl Plan {
    pub fn new(list: &str) -> Result<Self> {
        let mut groups = BTreeSet::new();
        for name in list.split(',') {
            let &(g, _) = GROUPS
                .iter()
                .find(|x| x.0 == name)
                .with_context(|| format!("unknown patch '{name}'"))?;
            groups.insert(g);
        }
        if groups.contains("feed") || groups.contains("downloads") {
            groups.insert("settings");
        }
        Ok(Self {
            groups,
            hits: BTreeMap::new(),
            event: None,
            speeds: None,
            one_tap: false,
        })
    }
    pub fn has(&self, name: &str) -> bool {
        self.groups.contains(name)
    }
    pub fn native(&self) -> bool {
        self.groups
            .iter()
            .any(|&g| !matches!(g, "login" | "seekbar"))
    }
    fn hit(&mut self, n: &'static str) {
        *self.hits.entry(n).or_default() += 1;
    }
    pub fn verify(&self) -> Result<()> {
        let mut missing = vec![];
        for &(name, targets) in GROUPS {
            if self.has(name) {
                for &t in targets {
                    if !self.hits.contains_key(t) {
                        missing.push(t);
                    }
                }
            }
        }
        if self.native() && !self.hits.contains_key("context") {
            missing.push("context");
        }
        if self.one_tap && !self.hits.contains_key("oneTap") {
            missing.push("oneTap");
        }
        ensure!(
            missing.is_empty(),
            "missing fingerprints: {}",
            missing.join(", ")
        );
        Ok(())
    }
    pub fn report(&self) {
        for (name, n) in &self.hits {
            println!("{name}: {n}");
        }
    }

    // These event and multiplier classes are obfuscated and may reside in another DEX.
    pub fn discover(&mut self, d: &Dex) -> Result<()> {
        d.visit(|m| {
            if self.has("clear")
                && m.class.ends_with("/ClearModePanelComponent;")
                && m.name == "onClearModeEvent"
            {
                let event = m
                    .params
                    .first()
                    .and_then(|s| s.strip_prefix('L'))
                    .and_then(|s| s.strip_suffix(';'))
                    .context("missing clear event type")?;
                self.event = Some(event.into());
            }
            if self.has("speed") && m.class == PANEL && m.name == "onFeedSpeedSelectedEvent" {
                let mut refs = vec![];
                for &p in &m.offsets {
                    if matches!(m.code[p] as u8, 0x71 | 0x77) {
                        let sig = d.method(m.code[p + 1])?;
                        if sig.ends_with("(Lcom/ss/android/ugc/aweme/feed/model/Aweme;)F")
                            && !refs.contains(&sig)
                        {
                            refs.push(sig);
                        }
                    }
                }
                self.speeds = Some(
                    refs.try_into()
                        .map_err(|_| anyhow::anyhow!("expected two speed helpers"))?,
                );
            }
            Ok(())
        })
    }

    pub fn edits(&mut self, d: &Dex) -> Result<Vec<Edit>> {
        let mut out = vec![];
        let mut speed_candidates = BTreeMap::new();
        // Precompute the few call references of interest once per DEX.
        let mut calls = BTreeMap::new();
        if self.has("sim") || self.has("share") {
            for id in 0..d.method_count() {
                let id = id as u16;
                let key = match d.method_name(id)? {
                    "putExtra" if self.has("share") && d.method(id)? == PUT => "sanitize",
                    "getSimCountryIso" | "getNetworkCountryIso" => "country",
                    "getSimOperator" | "getNetworkOperator" => "operator",
                    "getSimOperatorName" | "getNetworkOperatorName" => "carrier",
                    _ => continue,
                };
                if key != "sanitize" {
                    if !self.has("sim") {
                        continue;
                    }
                    let sig = d.method(id)?;
                    if !sig.starts_with("Landroid/telephony/TelephonyManager;->")
                        || !sig.ends_with(")Ljava/lang/String;")
                    {
                        continue;
                    }
                }
                calls.insert(id, key);
            }
        }
        d.visit(|m| {
            let c = &m.code;
            let this = m.regs - m.ins;
            let instance = m.access & 8 == 0;
            if self.native() && instance && m.ret == "V" {
                let reg = match (m.class, m.name) {
                    ("Lcom/ss/android/ugc/aweme/main/MainActivity;", "onCreate")
                        if m.params == ["Landroid/os/Bundle;"] =>
                    {
                        Some(this)
                    }
                    (
                        "Lcom/ss/android/ugc/aweme/legoImp/task/JatoInitTask;"
                        | "Lcom/ss/android/ugc/aweme/legoImp/task/StoreRegionInitTask;",
                        "run",
                    ) if m.params == [CONTEXT] => Some(this + 1),
                    _ => None,
                };
                if let Some(reg) = reg {
                    out.push(one(m, 0, reg, "context(Landroid/content/Context;)V", false));
                    self.hit("context");
                }
            }
            if self.has("login") && m.class.ends_with("/MandatoryLoginService;") {
                let name = match m.name {
                    "enableForcedLogin" => Some("enableForcedLogin"),
                    "shouldShowForcedLogin" => Some("shouldShowForcedLogin"),
                    _ => None,
                };
                if let Some(n) = name {
                    out.push(early(m, 0)?);
                    self.hit(n);
                    return Ok(());
                }
            }
            if self.has("downloads")
                && m.class.ends_with("/ACLCommonShare;")
                && m.access & 17 == 17
                && m.ret == "I"
            {
                match m.name {
                    "getCode" => {
                        out.push(early(m, 0)?);
                        self.hit("getCode");
                        return Ok(());
                    }
                    "getShowType" => {
                        out.push(early(m, 2)?);
                        self.hit("getShowType");
                        return Ok(());
                    }
                    "getTranscode" => {
                        // A one-register instance getter aliases v0 and p0.
                        // Grow its frame so the original receiver survives the test.
                        let mut getter =
                            Edit::insert(m.id, 0, vec![0x71, 0, 0, 0xa, 0x38, 4, 0x1012, 0xf])
                                .method(1, hook("watermark()Z"));
                        if this == 0 {
                            ensure!(
                                instance && m.ins == 1,
                                "unexpected transcode getter parameters"
                            );
                            getter = getter.extra_register();
                            out.push(getter);
                            out.push(Edit::insert(m.id, 0, vec![0x1007]));
                        } else {
                            out.push(getter);
                        }
                        self.hit("getTranscode");
                    }
                    _ => {}
                }
            }
            if self.has("google") {
                let tap = m.class == "Lcom/bytedance/lobby/google/GoogleOneTapAuth;";
                self.one_tap |= tap;
                if (m.class == GOOGLE || tap)
                    && m.access & 17 == 17
                    && m.ret == "Z"
                    && m.params.is_empty()
                {
                    let key = if tap { "oneTap" } else { "available" };
                    if !self.hits.contains_key(key) {
                        out.push(early(m, 1)?);
                        self.hit(key);
                    }
                    return Ok(());
                }
            }
            if self.has("speed") && m.params == [AWEME] {
                let entry = speed_candidates.entry(m.class).or_insert((0, None));
                match (m.name, m.ret) {
                    ("LIZ", "Z") if m.access & 9 == 9 => entry.1 = Some(early(m, 1)?),
                    ("LIZIZ", "F") => entry.0 |= 1,
                    ("LIZJ", "F") => entry.0 |= 2,
                    _ => {}
                }
            }
            if self.has("speed")
                && instance
                && m.class == PANEL
                && m.name == "onFeedSpeedSelectedEvent"
            {
                ensure!(this > 0, "no local in speed handler");
                let refs = self.speeds.as_ref().context("missing speed methods")?;
                out.push(
                    Edit::insert(
                        m.id,
                        0,
                        vec![0x174, 0, this, 0xc, 0x1071, 0, 0, 0xa, 0x1071, 0, 0],
                    )
                    .method(1, format!("{PANEL}->LIZLLL(){AWEME}"))
                    .method(5, &refs[0])
                    .method(9, hook("speed(F)V")),
                );
                self.hit("speed");
            }
            if self.has("clear")
                && m.class.ends_with("/ClearModePanelComponent;")
                && m.name == "onClearModeEvent"
            {
                let &pc = m
                    .offsets
                    .iter()
                    .find(|&&p| c[p] as u8 == 0x55)
                    .context("no clear state field")?;
                out.push(one(m, pc + 2, (c[pc] >> 8) & 15, "clear(Z)V", false));
                self.hit("clear");
            }
            if (self.has("speed") || self.has("clear"))
                && instance
                && m.class == PANEL
                && m.name == "onRenderFirstFrame"
                && m.params == [STRING]
                && m.ret == "V"
            {
                self.render(d, m, &mut out)?;
            }
            if self.has("feed") {
                if let Some((name, target)) = feed_target(m) {
                    for &pc in &m.offsets {
                        if c[pc] as u8 == 0x11 {
                            out.push(
                                Edit::replace(m.id, pc, 1, vec![0x177, 0, c[pc] >> 8, c[pc]])
                                    .method(1, hook(&format!("{target}(Ljava/lang/Object;)V"))),
                            );
                            self.hit(name);
                        }
                    }
                }
            }
            if self.has("settings") && instance {
                self.settings(d, m, &mut out)?;
            }
            self.instructions(d, m, &calls, &mut out)
        })?;
        for e in speed_candidates
            .into_values()
            .filter(|v| v.0 == 3)
            .filter_map(|v| v.1)
        {
            if !self.hits.contains_key("speedAvailable") {
                out.push(e);
                self.hit("speedAvailable");
            }
        }
        Ok(out)
    }
    fn render(&mut self, d: &Dex, m: &Method, out: &mut Vec<Edit>) -> Result<()> {
        let this = m.regs - m.ins;
        ensure!(this > 0, "no local for render hook");
        let mut code = vec![];
        if self.has("speed") {
            ensure!(this >= 3, "render requires three local registers");
            let field = d.find_field(&format!(
                "{PANEL}->LLLLLLZ:Lcom/ss/android/ugc/aweme/feed/controller/I18nPlayerController;"
            ))?;
            code.extend([
                0x174, 0, this, 0xc, // current Aweme
                0x71, 0, 0, 0x10a, // saved speed
                0x1071, 0, 0, 0x20a, 0x21c8, // multiply by current multiplier
                0x08, this, 0x54, field, // move-object/from16 and iget-object
                0x38, 5, 0x206e, 0, 0x10, // skip a null controller
            ]);
        }
        let i = code.len();
        if self.has("clear") {
            code.extend([0x1b, 0, 0, 0x1071, 0, 0]);
        }
        let mut edit = Edit::insert(m.id, 0, code);
        if self.has("speed") {
            let refs = self.speeds.as_ref().context("missing speed methods")?;
            edit = edit
                .method(1, format!("{PANEL}->LIZLLL(){AWEME}"))
                .method(5, hook("getSpeed()F"))
                .method(9, &refs[1])
                .method(
                    20,
                    "Lcom/ss/android/ugc/aweme/feed/controller/PlayerController;->LIZ(F)V",
                );
            self.hit("renderSpeed");
        }
        if self.has("clear") {
            edit = edit
                .string(
                    i + 1,
                    self.event.as_ref().context("missing clear event class")?,
                )
                .method(i + 4, hook("restoreClear(Ljava/lang/String;)V"));
            self.hit("renderClear");
        }
        out.push(edit);
        Ok(())
    }

    fn settings(&mut self, d: &Dex, m: &Method, out: &mut Vec<Edit>) -> Result<()> {
        let this = m.regs - m.ins;
        let c = &m.code;
        if m.class
            == "Lcom/ss/android/ugc/aweme/setting/ui/rvmpcompose/SettingsComposeRvmpFragment;"
            && m.name == "onCreateView"
            && m.ret == VIEW
        {
            for &p in &m.offsets {
                if c[p] as u8 != 0x11 {
                    continue;
                }
                let r = c[p] >> 8;
                // At return, all other locals are dead. Stage high registers in v0:v1.
                let (words, operand) = if this < 16 && r < 16 {
                    (vec![0x2071, 0, this | (r << 4), 0xc | (r << 8), c[p]], 1)
                } else {
                    ensure!(this >= 2, "cannot stage high settings registers");
                    (vec![0x108, r, 0x08, this, 0x2071, 0, 0x10, 0xc, 0x11], 5)
                };
                out.push(Edit::replace(m.id, p, 1, words).method(
                    operand,
                    hook("wrap(Ljava/lang/Object;Landroid/view/View;)Landroid/view/View;"),
                ));
                self.hit("wrap");
            }
        }
        if m.class.ends_with("/AdPersonalizationActivity;")
            && m.name == "onCreate"
            && m.ret == "V"
            && m.params == ["Landroid/os/Bundle;"]
        {
            let mut super_call = None;
            for &pc in &m.offsets {
                let op = c[pc] as u8;
                if matches!(op, 0x6f | 0x75)
                    && d.method(c[pc + 1])?
                        .ends_with("->onCreate(Landroid/os/Bundle;)V")
                {
                    let receiver = if op == 0x6f {
                        c[pc + 2] & 15
                    } else {
                        c[pc + 2]
                    };
                    super_call = Some((pc, receiver));
                    break;
                }
            }
            let (pc, receiver) = super_call.context("missing super.onCreate")?;
            ensure!(m.ins == 2 && m.regs <= 255, "unsupported settings frame");
            // Adding one register shifts the two incoming references. Move them
            // back on entry so every original instruction keeps its operands.
            let scratch = m.regs << 8;
            out.push(
                Edit::insert(
                    m.id,
                    0,
                    vec![
                        (this << 8) | 0x08,
                        this + 1,
                        ((this + 1) << 8) | 0x08,
                        this + 2,
                    ],
                )
                .extra_register(),
            );
            out.push(
                Edit::insert(
                    m.id,
                    pc + 3,
                    vec![0x177, 0, receiver, scratch | 0xa, scratch | 0x38, 3, 0xe],
                )
                .method(1, hook("init(Landroid/app/Activity;)Z")),
            );
            self.hit("init");
        }
        Ok(())
    }

    fn instructions(
        &mut self,
        d: &Dex,
        m: &Method,
        calls: &BTreeMap<u16, &'static str>,
        out: &mut Vec<Edit>,
    ) -> Result<()> {
        let c = &m.code;
        let mut download = 0;
        let mut sign_in = false;
        let mut last_text = None;
        let start = out.len();
        for (i, &pc) in m.offsets.iter().enumerate() {
            let op = c[pc] as u8;
            if matches!(op, 0x1a | 0x1b) {
                let id = u32::from(c[pc + 1])
                    | if op == 0x1b {
                        u32::from(c[pc + 2]) << 16
                    } else {
                        0
                    };
                match d.string(id)? {
                    "/" => download |= 1,
                    "/Camera" => download |= 2,
                    "/Camera/" => download |= 4,
                    "video/mp4" => download |= 8,
                    "getSignInIntent" => sign_in = true,
                    "android.intent.extra.TEXT" => last_text = Some((i, c[pc] >> 8)),
                    "can not show seekbar, state: 1, not in resume" if self.has("seekbar") => {
                        out.truncate(start);
                        out.push(early(m, 1)?);
                        self.hit("showSeek");
                        return Ok(());
                    }
                    "seekbar show type change, change to:" if self.has("seekbar") => {
                        ensure!(
                            m.params.last() == Some(&"I") && (1..=256).contains(&m.regs),
                            "unexpected seekbar setter"
                        );
                        out.push(Edit::insert(m.id, 0, vec![0x13 | ((m.regs - 1) << 8), 100]));
                        self.hit("setSeek");
                    }
                    _ => {}
                }
            }
            if !matches!(op, 0x6e | 0x74) {
                continue;
            }
            let Some(&target) = calls.get(&c[pc + 1]) else {
                continue;
            };
            if target == "sanitize" {
                let Some((idx, key)) = last_text else {
                    continue;
                };
                if i - idx >= 12 {
                    continue;
                }
                let regs = c[pc + 2];
                let (k, v) = if op == 0x6e {
                    ((regs >> 4) & 15, (regs >> 8) & 15)
                } else {
                    ensure!(regs <= 253, "share register too high");
                    (regs + 1, regs + 2)
                };
                if k != key {
                    continue;
                }
                let mut words = vec![0x177, 0, v, 0x0c | (v << 8)];
                words.extend_from_slice(&c[pc..pc + 3]);
                out.push(
                    Edit::replace(m.id, pc, 3, words)
                        .method(1, hook("sanitize(Ljava/lang/String;)Ljava/lang/String;")),
                );
                self.hit(target);
            } else if let Some(&result) = c.get(pc + 3).filter(|&&w| w as u8 == 0xc) {
                out.push(one(
                    m,
                    pc + 4,
                    result >> 8,
                    &format!("{target}({STRING}){STRING}"),
                    true,
                ));
                self.hit(target);
            }
        }
        if self.has("google") && sign_in && m.class == GOOGLE && m.access & 9 == 9 && m.ret == "V" {
            for &p in &m.offsets {
                if matches!(c[p] as u8,0x6e..=0x72|0x74..=0x78)
                    && d.method(c[p + 1])?.ends_with(")Landroid/content/Intent;")
                    && c.get(p + 3).is_some_and(|&w| w as u8 == 0xc)
                {
                    out.push(one(
                        m,
                        p + 4,
                        c[p + 3] >> 8,
                        &format!("redirect({INTENT}){INTENT}"),
                        true,
                    ));
                    self.hit("redirect");
                    break;
                }
            }
        }
        if self.has("downloads")
            && download == 15
            && m.access & 9 == 9
            && m.ret == "Landroid/net/Uri;"
            && m.params == [CONTEXT, STRING]
        {
            for window in m.offsets.windows(5) {
                let p = window[0];
                if c[p] as u8 != 0x62
                    || !d
                        .field(c[p + 1])?
                        .starts_with("Landroid/os/Environment;->DIRECTORY_")
                {
                    continue;
                }
                let call = window[1];
                let append="Ljava/lang/StringBuilder;->append(Ljava/lang/String;)Ljava/lang/StringBuilder;";
                ensure!(
                    c[call] as u8 == 0x6e
                        && d.method(c[call + 1])? == append
                        && matches!(c[window[2]] as u8, 0x1a | 0x1b)
                        && c[window[3]] as u8 == 0x6e
                        && d.method(c[window[3] + 1])? == append,
                    "unexpected download path builder"
                );
                let r = c[p] >> 8;
                ensure!(r < 16, "high path register");
                let words = vec![
                    0x71,
                    0,
                    0,
                    0xc | (r << 8),
                    0x206e,
                    c[call + 1],
                    (c[call + 2] & 15) | (r << 4),
                ];
                out.push(
                    Edit::replace(m.id, p, window[4] - p, words)
                        .method(1, hook("path()Ljava/lang/String;")),
                );
                self.hit("path");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_needs_both_class_and_signature() {
        let mut m = Method {
            id: 0,
            class: FEED_API,
            name: "LIZIZ",
            access: 1,
            params: vec![],
            ret: FEED,
            regs: 1,
            ins: 1,
            code: vec![0x11],
            offsets: vec![0],
        };
        assert_eq!(feed_target(&m), Some(("feed2", "feed")));
        m.ret = "V";
        assert_eq!(feed_target(&m), None);
        m.class = "Lx/Y;";
        m.name = "LIZ";
        m.ret = FOLLOW;
        m.params = vec!["I"; 19];
        assert_eq!(feed_target(&m), None);
        m.params.push("I");
        assert_eq!(feed_target(&m), Some(("follow", "follow")));
    }

    #[test]
    fn incomplete_patch_group_is_rejected() {
        let mut plan = Plan::new("feed").unwrap();
        assert!(plan.verify().is_err());
        assert!(plan.has("settings"));
        assert!(Plan::new("downloads").unwrap().has("settings"));
        for name in [
            "feed1", "feed2", "service", "follow", "context", "wrap", "init",
        ] {
            plan.hit(name);
        }
        assert!(plan.verify().is_ok());
        assert!(Plan::new("typo").is_err());
    }
}
