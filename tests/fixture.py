"""Build a synthetic unsigned APK for optional end-to-end tests.

Run 'python tests/fixture.py OUTPUT.apk' with Python 3.9+, JAVA_HOME (JDK 17)
and ANDROID_HOME (Android SDK platform 34 and build-tools 34.0.0).
No Java, SDK or Python dependencies are required by the Rust patcher.
"""

import argparse
import os
import random
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

# Keep both analytics entries. The original binary XML patch requires exactly two.
MANIFEST = """<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.zhiliaoapp.musically" android:versionName="48.1.3"
    android:versionCode="2024801030">
    <uses-sdk android:minSdkVersion="24" android:targetSdkVersion="34"/>
    <queries>
        <package android:name="com.zhiliao.musically.livewallpaper"/>
    </queries>
    <application android:label="Synthetic patcher fixture">
        <activity android:name="com.ss.android.ugc.aweme.main.MainActivity" android:exported="true"/>
        <meta-data android:name="google_analytics_automatic_screen_reporting_enabled" android:value="false"/>
        <meta-data android:name="google_analytics_automatic_screen_reporting_enabled" android:value="false"/>
        <meta-data android:name="com.google.android.gms.cast.framework.OPTIONS_PROVIDER_CLASS_NAME"
            android:value="com.ss.chromecast.source.impl.CastOptionsProvider"/>
        <meta-data android:name="fixture.original" android:value="retain"/>
    </application>
</manifest>
"""

IMPORTS = """
import android.app.Activity;
import android.content.*;
import android.os.*;
import android.net.Uri;
import android.view.*;
import android.telephony.TelephonyManager;
import com.ss.android.ugc.aweme.feed.model.*;
import com.ss.android.ugc.aweme.feed.controller.*;
import com.ss.android.ugc.aweme.follow.presenter.*;
import com.ss.android.ugc.governance.eventbus.IEvent;
"""


def sources(root):
    def java(name, body="", base=""):
        package, cls = name.rsplit(".", 1)
        code = f"package {package};\n{IMPORTS}public class {cls} {base} {{\n{body}\n}}\n"
        (root / f"{cls}.java").write_text(code, encoding="utf-8")

    aw = "com.ss.android.ugc.aweme."
    model = aw + "feed.model."
    java(aw + "main.MainActivity", """
        public void onCreate(Bundle state) {
            super.onCreate(state);
            setTitle("Synthetic patcher test");
        }
        public void onResume() {
            super.onResume();
        }
        public boolean dispatchKeyEvent(KeyEvent event) {
            boolean handled = super.dispatchKeyEvent(event);
            return handled;
        }
    """, "extends Activity")
    for task in ("JatoInitTask", "StoreRegionInitTask"):
        java(aw + "legoImp.task." + task, """
            public void run(Context ctx) { android.util.Log.i("fixture", ctx.getPackageName()); }
        """)

    java(model + "Aweme", "public boolean isAd() { return false; }")
    items = "public java.util.List<Aweme> items = new java.util.ArrayList<>();"
    java(model + "FeedItemList", items)
    java(aw + "follow.presenter.FollowFeedList", items)
    java(aw + "feed.api.FeedApiService", """
        public FeedItemList fetchFeedList() { return new FeedItemList(); }
    """)
    java(aw + "feed.api.FeedApi", """
        public static FeedItemList LIZ(boolean flag) {
            if (flag) return null;
            return new FeedItemList();
        }
        public static FeedItemList LIZIZ() { return new FeedItemList(); }
    """)
    args = ", ".join(f"int p{i}" for i in range(21))
    java(aw + "follow.presenter.FollowService",
         f"public FollowFeedList LIZ({args}) {{ return new FollowFeedList(); }}")

    java(model + "ACLCommonShare", """
        public final int getCode() { return 3; }
        public final int getShowType() { return 1; }
        public final int getTranscode() { return 0; }
    """)
    java(model + "Downloads", """
        public static Uri getUri(Context ctx, String name) {
            StringBuilder sb = new StringBuilder("/");
            sb.append(Environment.DIRECTORY_DCIM);
            sb.append("/Camera/");
            sb.append(name);
            ctx.getSharedPreferences("video/mp4", 0).edit().putString("/Camera", name).apply();
            return Uri.parse(sb.toString());
        }
    """)
    java(model + "MandatoryLoginService", """
        public boolean enableForcedLogin() { return true; }
        public boolean shouldShowForcedLogin() { return true; }
    """)
    java(model + "Seekbar", """
        public boolean shouldShowSeekBar() {
            android.util.Log.i("fixture", "can not show seekbar, state: 1, not in resume");
            return false;
        }
        public void setSeekBarShowType(int type) {
            android.util.Log.i("seekbar show type change, change to:", String.valueOf(type));
        }
    """)
    java(model + "Speed", """
        public static boolean LIZ(Aweme a) { return false; }
        public static float LIZIZ(Aweme a) { return 1f; }
        public static float LIZJ(Aweme a) { return 2f; }
    """)
    java("com.ss.android.ugc.governance.eventbus.IEvent")
    java(model + "ClearEvent", """
        public boolean enabled;
        public ClearEvent(int type, String source, String name, boolean enabled) {
            this.enabled = enabled;
        }
        public IEvent post() { return this; }
    """, "extends IEvent")
    java(aw + "feed.panel.ClearModePanelComponent", """
        public void onClearModeEvent(ClearEvent ev) { System.out.println(ev.enabled); }
    """)
    java(aw + "feed.adapter.VideoViewCell", """
        public void onPlayCompletedFirstTime(String id) {}
    """)
    java(aw + "commentv2.commentpage.commonvideo.BaseCommentPageContainerFragment", """
        public void onResume() {}
        public void onPause() {}
        public void onDestroyView() {}
    """)
    java(aw + "setting.services.AppUpdateService", """
        public void LIZJ(boolean force, Object cb) {}
    """)
    java(aw + "setting.lego.BetaAppTask", """
        public void run(Context ctx) {}
    """)
    java(aw + "feed.controller.PlayerController",
         "public void applyRate(float speed) { System.out.println(speed); }")
    java(aw + "feed.controller.I18nPlayerController", base="extends PlayerController")
    java(aw + "feed.panel.BaseListFragmentPanel", """
        public I18nPlayerController player = new I18nPlayerController();
        public Aweme LJI() { return new Aweme(); }
        public Aweme mJ() { return null; }
        public final String e7(boolean x) { return x ? "homepage" : "follow"; }
        public void onRenderFirstFrame(String from) {
            android.util.Log.d("fixture", from);
            System.out.println(new ClearEvent(1, from, "test", false).post());
        }
        public void onFeedSpeedSelectedEvent(Object evt) {
            Aweme a = LJI();
            player.applyRate(Speed.LIZIZ(a) * Speed.LIZJ(a));
        }
    """)

    google = "com.bytedance.lobby.google."
    java(google + "GoogleAuth", """
        public final boolean available() { return false; }
        public static Intent getSignInIntent() { return new Intent("com.google.android.gms"); }
        public static void signIn(Activity activity) {
            android.util.Log.i("fixture", "getSignInIntent");
            Intent i = getSignInIntent();
            activity.startActivity(i);
        }
    """)
    java(google + "GoogleOneTapAuth", "public final boolean available() { return false; }")
    java(aw + "setting.ui.rvmpcompose.SettingsComposeRvmpFragment", """
        public View onCreateView(LayoutInflater inflater, ViewGroup p, Bundle state) {
            return new View(inflater.getContext());
        }
    """, "extends android.app.Fragment")
    java(aw + "setting.ui.SettingNewVersionFragment", """
        public void initUnitManger() {
            android.util.Log.d("fixture", "pls pass item or extends the EventUnit");
            android.util.Log.d("ExposeItem(title=", ", icon=");
        }
    """)
    java("com.bytedance.ies.ugc.aweme.commercialize.compliance.personalization.AdPersonalizationActivity",
         'public void onCreate(Bundle b) { super.onCreate(b); setTitle("Ads"); }',
         "extends Activity")
    java("X.Share", r"""
        public static final Share LIZLLL(int i, String a, String b, String c) {
            android.util.Log.d("fixture", "getShortShareUrlObservab\u2026ongUrl, subBizSceneValue)");
            return new Share();
        }
        public Intent send(Intent i, String text) { return i.putExtra(Intent.EXTRA_TEXT, text); }
        public String[] sim(TelephonyManager t) {
            return new String[]{t.getSimCountryIso(), t.getSimOperator(), t.getSimOperatorName(),
                t.getNetworkCountryIso(), t.getNetworkOperator(), t.getNetworkOperatorName()};
        }
    """)

    # UI & Privacy patch stubs
    java("com.bytedance.tiktok.homepage.mainfragment.BottomTabProtocol", "public boolean enable() { return true; }")
    java("com.bytedance.tiktok.homepage.mainfragment.TopTabProtocol", "public boolean enable() { return true; }")
    java(aw + "ecommerce.mall.ShopBottomTabProtocol", "public boolean enable() { return false; }",
         "extends com.bytedance.tiktok.homepage.mainfragment.BottomTabProtocol")
    java(aw + "tab.FriendsTabProtocol", "public boolean enable() { return true; }",
         "extends com.bytedance.tiktok.homepage.mainfragment.BottomTabProtocol")
    java(aw + "feed.ui.FollowTabProtocol", "public boolean enable() { return true; }",
         "extends com.bytedance.tiktok.homepage.mainfragment.TopTabProtocol")
    java(aw + "ecommerce.mall.ECommerceMallService", """
        public boolean shouldShowMallTab() { return false; }
        public boolean shouldShowMallTopTab() { return true; }
        public boolean hitTopTabExpExperiment() { return true; }
    """)
    java(aw + "feed.assem.videocomment.VideoCommentAssem", """
        public static boolean is() { return true; }
        public void ps(View v, Object a) { v.setHapticFeedbackEnabled(true); }
    """)
    java(aw + "experiment.CommentWithStickerExp", "public static boolean LIZIZ() { return true; }")
    java(aw + "profile.model.User")
    java("X.ProfileTabFilter", """
        public static java.util.List LIZIZ(java.util.List list, com.ss.android.ugc.aweme.profile.model.User u) {
            android.util.Log.d("profile_tab_repost", "profile_tab_public_post");
            return list;
        }
    """)
    java("com.bytedance.touchpoint.ui.pendant.SpecActWidget", "public void bind(ViewGroup root) {}")
    java("com.ss.android.ugc.profile.business.ug.ProfileNavbarActivityProtocol", "public boolean LJJLIIIJL() { return true; }")
    java("com.ss.android.ugc.profile.business.ci.viewer.api.ProfileViewerApiService", """
        public static final ProfileViewerApiService LIZIZ = new ProfileViewerApiService();
        public Object reportView(String a, String b, String c) { return a; }
    """)
    java("com.ss.android.ugc.profile.platform.base.viewmodel.ProfilePlatformViewModel", """
        public void wa3(boolean flag) {
            if (flag) {
                com.ss.android.ugc.profile.business.ci.viewer.api.ProfileViewerApiService.LIZIZ.reportView("1", "2", "3");
            } else {
                android.util.Log.d("fixture", "skip");
            }
            android.util.Log.d("fixture", "done");
        }
    """)
    java(aw + "inbox.skylight.InboxSkylightWidgetV2", """
        public static final java.util.List EMPTY = java.util.Collections.emptyList();
        public Object pod;
        public java.util.List Nr() {
            if (pod != null) {
                java.util.List r = java.util.Collections.singletonList(pod);
                if (r != null) return r;
            }
            return EMPTY;
        }
    """)
    java("androidx.fragment.app.Fragment")
    java(aw + "setting.ui.rvmpcompose.group.BaseGroupSettingsVM", """
        public java.util.List ba3(androidx.fragment.app.Fragment f) { return new java.util.ArrayList(); }
    """)
    java(aw + "screenadaption.adaptionparams.ScreenAdaptionResult", """
        public int topSpaceHeight, bottomSpaceHeight, screenHeight, screenWidth, statusBarHeight, appNavHeight;
        public Integer virtualBarHeight;
        public ScreenAdaptionResult(int a, int b, int c, int d, int e, int f, Integer g) {
            this.topSpaceHeight = a; this.bottomSpaceHeight = b; this.screenHeight = c;
            this.screenWidth = d; this.statusBarHeight = e; this.appNavHeight = f; this.virtualBarHeight = g;
        }
    """)
    java(aw + "videoadaption.adaptionhandler.FeedScreenContext", """
        public float statusBarHeight, screenWidth, screenHeight, topTabHeight, bottomBannerHeight, bottomTabHeight;
        public FeedScreenContext(float a, float b, float c, float d, float e, float f, java.util.List g, java.util.List h) {
            this.statusBarHeight = a; this.screenWidth = b; this.screenHeight = c;
            this.topTabHeight = d; this.bottomBannerHeight = e; this.bottomTabHeight = f;
        }
    """)
    java("kotlin.jvm.functions.Function0")
    java(aw + "videoadaption.adaptionparams.VideoAdaptionResult", """
        public int width = 1080, height = 1920;
        public Float translateX = 0f, translateY = 0f;
    """)
    java("X.VideoAdaptApply", """
        public static void LIZIZ(View v, com.ss.android.ugc.aweme.videoadaption.adaptionparams.VideoAdaptionResult r, kotlin.jvm.functions.Function0 cb) {
            if (v != null && r != null) v.setTranslationY(r.translateY);
        }
    """)

    # Live black-screen fix stubs
    java("com.bytedance.android.livesdk.livesetting.watchlive.player.LiveColdStartCoverSCExp",
         "public static boolean isEnable() { return true; }")
    java("com.bytedance.android.livesdk.livesetting.watchlive.player.LiveInnerStreamUseSurfaceControlExp",
         "public static boolean getEnable() { return true; }")
    java("com.bytedance.android.livesdk.livesetting.watchlive.firstscreen.LiveSurfaceViewSceneSetting",
         "public boolean isEnableScene(Object cfg) { return true; }")
    java("com.bytedance.android.livesdk.livesetting.watchlive.firstscreen.LiveUseSurfaceViewExperiment",
         "public boolean isEnable() { return true; }")
    java("X.LiveSurfaceMgr", """
        public boolean LIZLLL() {
            android.util.Log.d("live", "[SurfaceManager] shouldUseSurfaceControl, preview:");
            return true;
        }
    """)


def build(root, output):
    def run(*args):
        subprocess.run(args, cwd=root, check=True)

    exe = ".exe" if os.name == "nt" else ""
    jdk = Path(os.environ["JAVA_HOME"]).resolve() / "bin"
    sdk = Path(os.environ["ANDROID_HOME"]).resolve()
    tools = sdk / "build-tools/34.0.0"
    if not tools.is_dir():
        tools = sorted(
            (sdk / "build-tools").iterdir(),
            key=lambda p: tuple(int(x) for x in p.name.split(".") if x.isdigit()),
        )[-1]
    platform = sdk / "platforms/android-34/android.jar"
    if not platform.is_file():
        platform = sorted(
            (sdk / "platforms").glob("android-*/android.jar"),
            key=lambda p: tuple(int(x) for x in p.parent.name.split("-") if x.isdigit()),
        )[-1]
    sources(root)
    (root / "classes").mkdir()
    run(jdk / f"javac{exe}", "-encoding", "UTF-8", "--release", "8", "-g",
        "-cp", platform, "-d", "classes", *sorted(root.glob("*.java")))
    run(jdk / f"jar{exe}", "cf", "classes.jar", "-C", "classes", ".")
    run(jdk / f"java{exe}", "-cp", tools / "lib/d8.jar", "com.android.tools.r8.D8",
        "--min-api", "24", "--lib", platform, "--output", ".", "classes.jar")
    (root / "AndroidManifest.xml").write_text(MANIFEST, encoding="utf-8")
    run(tools / f"aapt2{exe}", "link", "--manifest", "AndroidManifest.xml",
        "-I", platform, "-o", "base.apk")
    with ZipFile(root / "base.apk", "a") as apk:
        apk.write(root / "classes.dex", "classes.dex", compress_type=ZIP_DEFLATED)
        apk.writestr("assets/decompressed.txt", b"fixture" * 1024, compress_type=ZIP_DEFLATED)
        # The large stored entry should pass through the patcher with bounded memory.
        rng = random.Random(12345)
        with apk.open("assets/stream.bin", "w") as stream:
            for _ in range(512):
                stream.write(rng.randbytes(65536))
    run(tools / f"zipalign{exe}", "4", "base.apk", output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new unsigned APK path")
    args = parser.parse_args()
    for var in ("JAVA_HOME", "ANDROID_HOME"):
        if not os.environ.get(var):
            parser.error(f"set {var} before building the fixture")
    with TemporaryDirectory() as temp:
        build(Path(temp), args.output.resolve())
    print(args.output.resolve())
