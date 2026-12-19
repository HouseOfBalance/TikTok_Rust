//! Match the TikTok patch set against decoded instructions, never raw byte patterns.
use crate::dex::{Dex, Edit, Method};
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};

mod speed;

const FEED_API: &str = "Lcom/ss/android/ugc/aweme/feed/api/FeedApi;";
const FEED: &str = "Lcom/ss/android/ugc/aweme/feed/model/FeedItemList;";
const FOLLOW: &str = "Lcom/ss/android/ugc/aweme/follow/presenter/FollowFeedList;";
const AWEME: &str = "Lcom/ss/android/ugc/aweme/feed/model/Aweme;";
const STRING: &str = "Ljava/lang/String;";
const CONTEXT: &str = "Landroid/content/Context;";
const PANEL: &str = "Lcom/ss/android/ugc/aweme/feed/panel/BaseListFragmentPanel;";
const GOOGLE: &str = "Lcom/bytedance/lobby/google/GoogleAuth;";
const CRED_MGR: &str = "Lcom/ss/android/ugc/aweme/account/login/passkey/CredentialManagerService;";
const GMS_AVAIL: &str = "Lcom/google/android/gms/common/GoogleApiAvailability;->getInstance()Lcom/google/android/gms/common/GoogleApiAvailability;";
const INTENT: &str = "Landroid/content/Intent;";
const VIEW: &str = "Landroid/view/View;";
const PUT:&str="Landroid/content/Intent;->putExtra(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;";

const MAIN_ACTIVITY: &str = "Lcom/ss/android/ugc/aweme/main/MainActivity;";
const BASE_ACTIVITY: &str = "Lcom/bytedance/ies/foundation/activity/BaseActivity;";
const VIDEO_CELL: &str = "Lcom/ss/android/ugc/aweme/feed/adapter/VideoViewCell;";
const COMMENT_PAGE: &str =
    "Lcom/ss/android/ugc/aweme/commentv2/commentpage/commonvideo/BaseCommentPageContainerFragment;";
const KEY_EVENT: &str = "Landroid/view/KeyEvent;";
const LIST: &str = "Ljava/util/List;";
const USER: &str = "Lcom/ss/android/ugc/aweme/profile/model/User;";
const FRAGMENT: &str = "Landroidx/fragment/app/Fragment;";

const BOTTOM_TAB: &str = "Lcom/bytedance/tiktok/homepage/mainfragment/BottomTabProtocol;";
const TOP_TAB: &str = "Lcom/bytedance/tiktok/homepage/mainfragment/TopTabProtocol;";
const MALL_SVC: &str = "Lcom/ss/android/ugc/aweme/ecommerce/mall/ECommerceMallService;";
const VIDEO_COMMENT: &str = "Lcom/ss/android/ugc/aweme/feed/assem/videocomment/VideoCommentAssem;";
const STICKER_EXP: &str = "Lcom/ss/android/ugc/aweme/experiment/CommentWithStickerExp;";
const STICKER_TRIG: &str =
    "Lcom/ss/android/ugc/aweme/comment/keyboard/keyboardv2/refactor/TypingStickerRecommendTrigger;";
const SPEC_ACT: &str = "Lcom/bytedance/touchpoint/ui/pendant/SpecActWidget;";
const NAV_ACTIVITY: &str = "Lcom/ss/android/ugc/profile/business/ug/ProfileNavbarActivityProtocol;";
const PROFILE_SHOP: &str =
    "Lcom/ss/android/ugc/profile/business/commerce/ProfileAdvancedFeatureShopProtocol;";
const PROFILE_SHOWCASE: &str =
    "Lcom/ss/android/ugc/profile/business/commerce/ProfileAdvancedFeatureShowcaseProtocol;";
const CREATOR_CELL: &str =
    "Lcom/ss/android/ugc/profile/business/user/creator/product/ContentCellCreatorToolProtocol;";
const AWEME_PAGER: &str =
    "Lcom/ss/android/ugc/profile/platform/business/tabs/container/AwemePagerAssem;";
const MINE_PAGER: &str =
    "Lcom/ss/android/ugc/profile/platform/business/tabs/container/MineAwemePagerAssem;";
const PROFILE_VM: &str =
    "Lcom/ss/android/ugc/profile/platform/base/viewmodel/ProfilePlatformViewModel;";
const REPORT_VIEW: &str =
    "Lcom/ss/android/ugc/profile/business/ci/viewer/api/ProfileViewerApiService;->reportView(";
const SKYLIGHT: &str = "Lcom/ss/android/ugc/aweme/inbox/skylight/InboxSkylightWidgetV2;";
const SETTINGS_VM: &str =
    "Lcom/ss/android/ugc/aweme/setting/ui/rvmpcompose/group/BaseGroupSettingsVM;";
const SCREEN_ADAPT: &str =
    "Lcom/ss/android/ugc/aweme/screenadaption/adaptionparams/ScreenAdaptionResult;";
const FEED_SCREEN_CTX: &str =
    "Lcom/ss/android/ugc/aweme/videoadaption/adaptionhandler/FeedScreenContext;";
const VIDEO_ADAPT: &str =
    "Lcom/ss/android/ugc/aweme/videoadaption/adaptionparams/VideoAdaptionResult;";
const APP_UPDATE_SVC: &str = "Lcom/ss/android/ugc/aweme/setting/services/AppUpdateService;";
const BETA_TASK: &str = "Lcom/ss/android/ugc/aweme/setting/lego/BetaAppTask;";
const PLAY_APP_UPDATE: &str = "Lcom/google/android/play/core/appupdate/j;";
const PLAY_UPDATE_INFO: &str = "Lcom/google/android/play/core/appupdate/a;";

const LIVE_COLD_COVER: &str =
    "Lcom/bytedance/android/livesdk/livesetting/watchlive/player/LiveColdStartCoverSCExp;";
const LIVE_SC_EXP: &str = "Lcom/bytedance/android/livesdk/livesetting/watchlive/player/LiveInnerStreamUseSurfaceControlExp;";
const LIVE_SV_SCENE: &str =
    "Lcom/bytedance/android/livesdk/livesetting/watchlive/firstscreen/LiveSurfaceViewSceneSetting;";
const LIVE_USE_SV: &str = "Lcom/bytedance/android/livesdk/livesetting/watchlive/firstscreen/LiveUseSurfaceViewExperiment;";
const LIVE_SM_STR: &str = "[SurfaceManager] shouldUseSurfaceControl, preview:";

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
    ("settings", &["wrap", "init"]),
    (
        "spen",
        &["spenAttach", "spenKey", "videoEnded", "commentGuard"],
    ),
    (
        "ui",
        &[
            "bottomTabs",
            "topTabs",
            "mallTab",
            "commentLongPress",
            "commentSticker",
            "profileTabs",
            "coins",
            "ghostProfile",
            "inboxSkylight",
            "settingsList",
            "fullVideo",
            "appUpdate",
        ],
    ),
    (
        "live",
        &[
            "liveColdCover",
            "liveSurfaceControl",
            "liveSurfaceScene",
            "liveUseSurfaceView",
            "liveSurfaceMgr",
        ],
    ),
];

pub struct Plan {
    groups: BTreeSet<&'static str>,
    hits: BTreeMap<&'static str, usize>,
    speeds: Option<speed::Speed>,
    one_tap: bool,
    cred_mgr: bool,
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
        if groups.contains("feed")
            || groups.contains("downloads")
            || groups.contains("spen")
            || groups.contains("ui")
        {
            groups.insert("settings");
        }
        Ok(Self {
            groups,
            hits: BTreeMap::new(),
            speeds: None,
            one_tap: false,
            cred_mgr: false,
        })
    }
    pub fn has(&self, name: &str) -> bool {
        self.groups.contains(name)
    }
    pub fn native(&self) -> bool {
        self.groups.iter().any(|&g| !matches!(g, "login" | "live"))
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
        if self.cred_mgr {
            for t in ["credGms", "credOneTap"] {
                if !self.hits.contains_key(t) {
                    missing.push(t);
                }
            }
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

    pub fn needs_discovery(&self) -> bool {
        self.has("speed") && self.speeds.is_none()
    }
    pub fn discover(&mut self, d: &Dex) -> Result<()> {
        d.visit(|m| {
            if self.has("speed") && m.class == PANEL && m.name == "onFeedSpeedSelectedEvent" {
                ensure!(self.speeds.is_none(), "ambiguous panel speed handler");
                self.speeds = Some(speed::Speed::resolve(d, m)?);
            }
            Ok(())
        })
    }

    pub fn edits(&mut self, d: &Dex) -> Result<Vec<Edit>> {
        let mut out = vec![];
        let mut availability = None;
        let mut speed_helpers = 0;
        let mut put_extra = None;
        if self.has("share") {
            for id in 0..d.method_count() {
                let id = id as u16;
                if d.method_name(id)? == "putExtra" && d.method(id)? == PUT {
                    put_extra = Some(id);
                    break;
                }
            }
        }
        d.visit(|m| {
            let c = &m.code;
            let this = m.regs - m.ins;
            let instance = m.access & 8 == 0;
            if self.native() && instance && m.ret == "V" {
                let reg = match (m.class, m.name) {
                    (MAIN_ACTIVITY, "onCreate") if m.params == ["Landroid/os/Bundle;"] => {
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
            if (self.has("spen") || self.has("ui"))
                && instance
                && m.class == MAIN_ACTIVITY
                && m.name == "onResume"
                && m.ret == "V"
                && m.params.is_empty()
            {
                out.push(one(m, 0, this, "attach(Landroid/app/Activity;)V", false));
                if self.has("spen") {
                    self.hit("spenAttach");
                }
            }
            if self.has("spen")
                && instance
                && m.name == "dispatchKeyEvent"
                && m.ret == "Z"
                && m.params == [KEY_EVENT]
                && (m.class == MAIN_ACTIVITY || m.superclass == BASE_ACTIVITY)
            {
                ensure!(this > 0, "no local in dispatchKeyEvent");
                out.push(
                    Edit::insert(m.id, 0, vec![0x0277, 0, this, 0x0a, 0x38, 4, 0x1012, 0x0f])
                        .method(
                            1,
                            hook("key(Landroid/app/Activity;Landroid/view/KeyEvent;)Z"),
                        ),
                );
                self.hit("spenKey");
            }
            if self.has("spen")
                && instance
                && m.class == VIDEO_CELL
                && m.name == "onPlayCompletedFirstTime"
                && m.ret == "V"
                && m.params == [STRING]
            {
                out.push(Edit::insert(m.id, 0, vec![0x71, 0, 0]).method(1, hook("videoEnded()V")));
                self.hit("videoEnded");
            }
            if self.has("spen")
                && instance
                && m.class == COMMENT_PAGE
                && m.ret == "V"
                && m.params.is_empty()
            {
                let target = match m.name {
                    "onResume" => Some("commentShow()V"),
                    "onPause" | "onDestroyView" => Some("commentHide()V"),
                    _ => None,
                };
                if let Some(sig) = target {
                    out.push(Edit::insert(m.id, 0, vec![0x71, 0, 0]).method(1, hook(sig)));
                    self.hit("commentGuard");
                }
            }
            if self.has("ui") && self.ui(d, m, &mut out)? {
                return Ok(());
            }
            if self.has("live") && self.live(d, m, &mut out)? {
                return Ok(());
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
                self.cred_mgr |= m.class == CRED_MGR;
                if (m.class == GOOGLE || tap)
                    && m.access & 17 == 17
                    && m.ret == "Z"
                    && m.params.is_empty()
                {
                    let key = if tap { "oneTap" } else { "available" };
                    if !self.hits.contains_key(key) {
                        ensure!(m.regs > 0, "no register in Google availability check");
                        // Use native GoogleAuth only when ReVanced GmsCore is installed;
                        // otherwise return false so TikTok seamlessly falls back to GoogleWebAuth.
                        out.push(
                            Edit::replace(m.id, 0, m.code.len(), vec![0x71, 0, 0, 0x0a, 0x0f])
                                .method(1, hook("hasGms()Z")),
                        );
                        self.hit(key);
                    }
                    return Ok(());
                }
            }
            // Obfuscated names here are fingerprints of actual definitions,
            // restricted to the class providing the handler's speed value.
            if m.access & 9 == 9
                && m.params == [AWEME]
                && self.speeds.as_ref().is_some_and(|s| s.owner == m.class)
            {
                match (m.name, m.ret) {
                    ("LIZ", "Z") => availability = Some(early(m, 1)?),
                    ("LIZIZ", "F") => speed_helpers |= 1,
                    ("LIZJ", "F") => speed_helpers |= 2,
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
                        vec![
                            0x100 | refs.getter_op,
                            refs.getter,
                            this,
                            0xc,
                            0x1071,
                            refs.value,
                            0,
                            0xa,
                            0x1071,
                            0,
                            0,
                        ],
                    )
                    .method(9, hook("speed(F)V")),
                );
                self.hit("speed");
            }
            if self.has("speed")
                && instance
                && m.class == PANEL
                && m.name == "onRenderFirstFrame"
                && m.params == [STRING]
                && m.ret == "V"
            {
                self.render(m, &mut out)?;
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
            self.instructions(d, m, put_extra, &mut out)
        })?;
        if let (3, Some(edit)) = (speed_helpers, availability) {
            out.push(edit);
            self.hit("speedAvailable");
        }
        Ok(out)
    }
    fn render(&mut self, m: &Method, out: &mut Vec<Edit>) -> Result<()> {
        let this = m.regs - m.ins;
        ensure!(this >= 3, "render requires three local registers");
        let refs = self.speeds.as_ref().context("missing speed methods")?;
        let code = vec![
            0x100 | refs.getter_op,
            refs.getter,
            this,
            0xc, // current Aweme
            0x71,
            0,
            0,
            0x10a, // saved speed
            0x1071,
            refs.multiplier,
            0,
            0x20a,
            0x21c8, // multiply by current multiplier
            0x08,
            this,
            0x54,
            refs.controller, // move-object/from16 and iget-object
            0x38,
            5,
            0x200 | refs.setter_op,
            refs.setter,
            0, // skip a null controller
        ];
        out.push(Edit::insert(m.id, 0, code).method(5, hook("getSpeed()F")));
        self.hit("renderSpeed");
        Ok(())
    }

    fn ui(&mut self, d: &Dex, m: &Method, out: &mut Vec<Edit>) -> Result<bool> {
        let instance = m.access & 8 == 0;
        let c = &m.code;
        if instance
            && m.superclass == BOTTOM_TAB
            && m.name == "enable"
            && m.ret == "Z"
            && m.params.is_empty()
        {
            if m.class.ends_with("/ShopBottomTabProtocol;") {
                out.push(early(m, 1)?);
                self.hit("bottomTabs");
                return Ok(true);
            }
            if !m.class.ends_with("/HomeTabProtocol;")
                && !m.class.ends_with("/NotificationTabProtocol;")
                && !m.class.ends_with("/ProfileTabProtocol;")
            {
                out.push(early(m, 0)?);
                self.hit("bottomTabs");
                return Ok(true);
            }
        }
        if instance
            && m.superclass == TOP_TAB
            && m.name == "enable"
            && m.ret == "Z"
            && m.params.is_empty()
            && !m.class.ends_with("/ForYouTabProtocol;")
        {
            out.push(early(m, 0)?);
            self.hit("topTabs");
            return Ok(true);
        }
        if instance && m.class == MALL_SVC && m.ret == "Z" && m.params.is_empty() {
            match m.name {
                "shouldShowMallTab" => {
                    out.push(early(m, 1)?);
                    self.hit("mallTab");
                    return Ok(true);
                }
                "shouldShowMallTopTab" | "hitTopTabExpExperiment" => {
                    out.push(early(m, 0)?);
                    self.hit("mallTab");
                    return Ok(true);
                }
                _ => {}
            }
        }
        if m.class == VIDEO_COMMENT {
            if !instance && m.ret == "Z" && m.params.is_empty() {
                out.push(early(m, 0)?);
                self.hit("commentLongPress");
                return Ok(true);
            }
            if instance && m.ret == "V" && m.params.len() == 2 && m.params[0] == VIEW {
                for &pc in &m.offsets {
                    if matches!(c[pc] as u8, 0x6e..=0x72 | 0x74..=0x78)
                        && d.method(c[pc + 1])?
                            == "Landroid/view/View;->setHapticFeedbackEnabled(Z)V"
                    {
                        out.push(early(m, 0)?);
                        self.hit("commentLongPress");
                        return Ok(true);
                    }
                }
            }
        }
        if !instance && m.class == STICKER_EXP && m.ret == "Z" && m.params.is_empty() {
            out.push(early(m, 0)?);
            self.hit("commentSticker");
            return Ok(true);
        }
        if instance && m.class == STICKER_TRIG && m.ret == "Z" && m.params.len() == 2 {
            out.push(early(m, 0)?);
            return Ok(true);
        }
        if m.ret == LIST && m.params == [LIST, USER] {
            let mut flags = 0u8;
            for &pc in &m.offsets {
                let op = c[pc] as u8;
                if matches!(op, 0x1a | 0x1b) {
                    let id = u32::from(c[pc + 1])
                        | if op == 0x1b {
                            u32::from(c[pc + 2]) << 16
                        } else {
                            0
                        };
                    match d.string(id)? {
                        "profile_tab_repost" => flags |= 1,
                        "profile_tab_public_post" => flags |= 2,
                        _ => {}
                    }
                }
            }
            if flags == 3 {
                for &pc in &m.offsets {
                    if c[pc] as u8 == 0x11 {
                        out.push(
                            Edit::replace(m.id, pc, 1, vec![0x177, 0, c[pc] >> 8, c[pc]])
                                .method(1, hook("profileTabs(Ljava/util/List;)V")),
                        );
                        self.hit("profileTabs");
                    }
                }
                return Ok(true);
            }
        }
        if instance
            && matches!(m.class, AWEME_PAGER | MINE_PAGER)
            && matches!(m.name, "iv" | "kv")
            && m.ret == LIST
        {
            for &pc in &m.offsets {
                if c[pc] as u8 == 0x11 {
                    out.push(
                        Edit::replace(m.id, pc, 1, vec![0x177, 0, c[pc] >> 8, c[pc]])
                            .method(1, hook("profileTabs(Ljava/util/List;)V")),
                    );
                    self.hit("profileTabs");
                }
            }
            return Ok(true);
        }
        if instance
            && matches!(m.class, PROFILE_SHOP | PROFILE_SHOWCASE)
            && m.ret == "V"
            && m.params.is_empty()
            && matches!(m.name, "LIZJ" | "LJJLL")
        {
            out.push(early(m, 0)?);
            return Ok(true);
        }
        if instance && m.class == CREATOR_CELL && m.ret == "V" && m.name == "LJZI" {
            out.push(early(m, 0)?);
            return Ok(true);
        }
        if instance
            && m.class == SPEC_ACT
            && m.ret == "V"
            && matches!(
                m.name,
                "bind" | "showNormalPendant" | "showOrHidePendant" | "showPetPendant"
            )
        {
            out.push(early(m, 0)?);
            self.hit("coins");
            return Ok(true);
        }
        if instance && m.class == NAV_ACTIVITY && m.ret == "Z" && m.params.is_empty() {
            out.push(early(m, 0)?);
            self.hit("coins");
            return Ok(true);
        }
        if m.class == PROFILE_VM && m.ret == "V" {
            for (idx, &pc) in m.offsets.iter().enumerate() {
                if !matches!(c[pc] as u8, 0x6e..=0x72 | 0x74..=0x78)
                    || !d.method(c[pc + 1])?.starts_with(REPORT_VIEW)
                {
                    continue;
                }
                let start = if idx > 0 && c[m.offsets[idx - 1]] as u8 == 0x62 {
                    m.offsets[idx - 1]
                } else {
                    pc
                };
                let end = m.offsets[idx + 1..]
                    .iter()
                    .take(24)
                    .copied()
                    .find(|&p| matches!(c[p] as u8, 0x28..=0x2a))
                    .context("missing reportView terminator branch")?;
                // Replace the reportView().subscribe() chain with in-place NOPs.
                out.push(Edit::replace(
                    m.id,
                    start,
                    end - start,
                    vec![0; end - start],
                ));
                self.hit("ghostProfile");
            }
        }
        if instance && m.class == SKYLIGHT && m.ret == LIST && m.params.is_empty() && c.len() >= 3 {
            let tail = c.len() - 3;
            let has_singleton = m.offsets.iter().any(|&pc| {
                matches!(c[pc] as u8, 0x6e..=0x72 | 0x74..=0x78)
                    && d.method(c[pc + 1]).is_ok_and(|s| {
                        s == "Ljava/util/Collections;->singletonList(Ljava/lang/Object;)Ljava/util/List;"
                    })
            });
            if has_singleton && c[tail] as u8 == 0x62 && c[c.len() - 1] as u8 == 0x11 {
                out.push(Edit::replace(m.id, 0, tail, vec![]));
                self.hit("inboxSkylight");
                return Ok(true);
            }
        }
        if instance && m.class == SETTINGS_VM && m.ret == LIST && m.params == [FRAGMENT] {
            for &pc in &m.offsets {
                if c[pc] as u8 == 0x11 {
                    out.push(
                        Edit::replace(m.id, pc, 1, vec![0x177, 0, c[pc] >> 8, c[pc]])
                            .method(1, hook("settingsList(Ljava/util/List;)V")),
                    );
                    self.hit("settingsList");
                }
            }
            return Ok(true);
        }
        let this = m.regs - m.ins;
        if instance
            && m.class == SCREEN_ADAPT
            && m.name == "<init>"
            && m.params == ["I", "I", "I", "I", "I", "I", "Ljava/lang/Integer;"]
        {
            ensure!(this + 6 < 16, "unexpected ScreenAdaptionResult registers");
            // Zero topSpaceHeight (p1), bottomSpaceHeight (p2), and appNavHeight (p6)
            // so the feed container spans the full screen height without black letterbox bars.
            out.push(Edit::insert(
                m.id,
                0,
                vec![
                    0x12 | ((this + 1) << 8),
                    0x12 | ((this + 2) << 8),
                    0x12 | ((this + 6) << 8),
                ],
            ));
            self.hit("fullVideo");
            return Ok(true);
        }
        if instance
            && m.class == FEED_SCREEN_CTX
            && m.name == "<init>"
            && m.params == ["F", "F", "F", "F", "F", "F", LIST, LIST]
        {
            ensure!(this + 6 < 16, "unexpected FeedScreenContext registers");
            // Zero statusBarHeight (p1), topTabHeight (p4), bottomBannerHeight (p5), bottomTabHeight (p6)
            // so TikTok's multi-container video scaler uses the entire full-screen viewport.
            out.push(Edit::insert(
                m.id,
                0,
                vec![
                    0x12 | ((this + 1) << 8),
                    0x12 | ((this + 4) << 8),
                    0x12 | ((this + 5) << 8),
                    0x12 | ((this + 6) << 8),
                ],
            ));
            self.hit("fullVideo");
            return Ok(true);
        }
        if !instance
            && m.ret == "V"
            && m.params == [VIEW, VIDEO_ADAPT, "Lkotlin/jvm/functions/Function0;"]
        {
            out.push(Edit::insert(m.id, 0, vec![0x0277, 0, this]).method(
                1,
                hook("adaptVideo(Landroid/view/View;Ljava/lang/Object;)V"),
            ));
            self.hit("fullVideo");
            return Ok(true);
        }
        if instance
            && ((m.class == APP_UPDATE_SVC
                && m.ret == "V"
                && m.params.len() == 2
                && m.params[0] == "Z")
                || (m.class == BETA_TASK
                    && m.name == "run"
                    && m.ret == "V"
                    && m.params == [CONTEXT])
                || (m.class == PLAY_APP_UPDATE
                    && m.ret == "Z"
                    && m.params == [PLAY_UPDATE_INFO, "I", "Landroid/app/Activity;", "I"]))
        {
            out.push(early(m, 0)?);
            self.hit("appUpdate");
            return Ok(true);
        }
        Ok(false)
    }

    fn live(&mut self, d: &Dex, m: &Method, out: &mut Vec<Edit>) -> Result<bool> {
        if m.ret != "Z" {
            return Ok(false);
        }
        let target = match (m.class, m.name) {
            (LIVE_COLD_COVER, "isEnable") if m.params.is_empty() => Some("liveColdCover"),
            (LIVE_SC_EXP, "getEnable") if m.params.is_empty() => Some("liveSurfaceControl"),
            (LIVE_SV_SCENE, "isEnableScene") if m.params.len() == 1 => Some("liveSurfaceScene"),
            (LIVE_USE_SV, "isEnable") if m.params.is_empty() => Some("liveUseSurfaceView"),
            _ => None,
        };
        if let Some(key) = target {
            out.push(early(m, 0)?);
            self.hit(key);
            return Ok(true);
        }
        if m.params.is_empty() {
            let c = &m.code;
            for &pc in &m.offsets {
                let op = c[pc] as u8;
                if matches!(op, 0x1a | 0x1b) {
                    let id = u32::from(c[pc + 1])
                        | if op == 0x1b {
                            u32::from(c[pc + 2]) << 16
                        } else {
                            0
                        };
                    if d.string(id)? == LIVE_SM_STR {
                        out.push(early(m, 0)?);
                        self.hit("liveSurfaceMgr");
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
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
        put_extra: Option<u16>,
        out: &mut Vec<Edit>,
    ) -> Result<()> {
        let c = &m.code;
        let mut download = 0;
        let mut sign_in = false;
        let check_cred =
            self.has("google") && m.class == CRED_MGR && m.ret == "Z" && m.params.is_empty();
        let mut cred_gms = false;
        let mut cred_google = false;
        let mut last_text = None;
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
                    "google" if check_cred => cred_google = true,
                    "android.intent.extra.TEXT" => last_text = Some((i, c[pc] >> 8)),
                    _ => {}
                }
            }
            if check_cred
                && matches!(op, 0x6e..=0x72 | 0x74..=0x78)
                && d.method(c[pc + 1])? == GMS_AVAIL
            {
                cred_gms = true;
            }
            if !matches!(op, 0x6e | 0x74) || put_extra != Some(c[pc + 1]) {
                continue;
            }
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
            self.hit("sanitize");
        }
        if cred_gms {
            out.push(early(m, 0)?);
            self.hit("credGms");
            return Ok(());
        }
        if cred_google {
            out.push(early(m, 0)?);
            self.hit("credOneTap");
            return Ok(());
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
            superclass: "Ljava/lang/Object;",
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

        let mut ui = Plan::new("ui").unwrap();
        assert!(ui.has("settings") && ui.native());
        assert!(ui.verify().is_err());
        for name in [
            "bottomTabs",
            "topTabs",
            "mallTab",
            "commentLongPress",
            "commentSticker",
            "profileTabs",
            "coins",
            "ghostProfile",
            "inboxSkylight",
            "settingsList",
            "fullVideo",
            "appUpdate",
            "context",
            "wrap",
            "init",
        ] {
            ui.hit(name);
        }
        assert!(ui.verify().is_ok());

        let mut live = Plan::new("live").unwrap();
        assert!(!live.native());
        assert!(live.verify().is_err());
        for name in [
            "liveColdCover",
            "liveSurfaceControl",
            "liveSurfaceScene",
            "liveUseSurfaceView",
            "liveSurfaceMgr",
        ] {
            live.hit(name);
        }
        assert!(live.verify().is_ok());

        let mut spen = Plan::new("spen").unwrap();
        assert!(spen.has("settings") && spen.native());
        assert!(spen.verify().is_err());
        for name in [
            "spenAttach",
            "spenKey",
            "videoEnded",
            "commentGuard",
            "context",
            "wrap",
            "init",
        ] {
            spen.hit(name);
        }
        assert!(spen.verify().is_ok());
    }
}
