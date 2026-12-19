# TikTok_Rust

A standalone Rust APK patcher and Android JNI runtime (`libtiktok_core.so`) for TikTok, originally derived from the [ReVanced TikTok patch set](https://github.com/kroune/revanced-tiktok-patches/tree/0b23529cee7a4d8d3b87db05f3f8f30f12daa664) and expanded with a Liquid Glass UI, Samsung S Pen Pro controls, Smart Auto-Scroll, livestream black-screen fixes, and aggressive slim packaging.

The host CLI (`tiktok-patcher`) decodes, rewrites, cross-DEX validates, packages, and APK-v2 signs directly in Rust with zero Java, smali, or ReVanced CLI runtime dependencies. Verified on `com.zhiliaoapp.musically` **48.0.4** (`~257 MB` arm64 slim APK, down from `~500 MB`). Supports both TikTok Global (`com.zhiliaoapp.musically`) and TikTok Asia (`com.ss.android.ugc.trill`).

This repository contains no TikTok APK, private signing key, or prebuilt binaries.

## Patch groups

| Patch | Default | Effect |
| --- | --- | --- |
| `feed` | Yes | In-memory feed & following filter: hides ads/promo music by default; optional toggles for Live, Shop, Story, photo posts, keywords, duration, view/like ranges (TikTok Shop stays visible by default for ordering). |
| `downloads` | Yes | Unlocks downloads, optional watermark removal, and configurable download folder (default `DCIM/TikTok`). |
| `settings` | Yes | Injects **TikTok Rust** settings into the root Settings screen (OLED dark UI, instant-saving switches/pills for Playback, Liquid Glass UI, Feed Filter, S Pen Pro, and Downloads). Auto-included by `feed`, `downloads`, `spen`, `ui`. |
| `share` | Yes | Strips tracking query strings from shared web URLs while preserving fragments. |
| `speed` | Yes | Unlocks playback speed controls and restores remembered playback speed dynamically across versions. |
| `login` | Yes | Disables client-side forced-login gates (server-side checks still apply). |
| `google` | Yes | Redirects Google Sign-In to [ReVanced GmsCore](https://github.com/ReVanced/GmsCore) when installed and cleanly falls back to Google WebAuth otherwise (bypassing Credential Manager/One-Tap mismatches). |
| `spen` | Yes | Samsung S Pen Air Actions & hover-button controls (`1x`, `2x`, `Hold` remappable to Next, Prev, Profile, Like, Pause, Toggle Auto-Scroll, **Toggle Clear Mode**, or Off) + **Smart Auto-Scroll** (auto-advances when video finishes or on a timer, automatically paused while comments, dialogs, keyboard, or non-Home tabs are open). |
| `ui` | Yes | **Liquid Glass collapsible floating dock** (4 tabs: Home, Shop, Inbox, Profile; elastic water-drop glide & drag; invisible bottom-right toggle; live opacity, bottom lift, auto-hide, and full-screen portrait video controls), clean 3-tab Profile (`Đã đăng`/`Lưu`/`Tim`), hidden `TikTok Studio` pill & expired story banner (keeps `Đơn hàng của bạn`), invisible-yet-clickable top Live/Search bar, ghost profile viewing, stripped creator/business/wallet clutter, hidden coins/inbox skylight/comment stickers, and **App Update / Play Core update prompt blocker**. |
| `live` | Yes | Fixes livestream black screen on patched/resigned APKs by disabling `SurfaceControl`/`SurfaceView` hardware overlay paths. |

## Build via GitHub Actions (recommended)

Workflow: [`.github/workflows/build-apk-release.yml`](.github/workflows/build-apk-release.yml)

1. Set a persistent signing key once in **Settings → Secrets and variables → Actions**:
   - Secret `SIGNING_KEY_BASE64`: base64 of a raw 32-byte P-256 private scalar (`signing.key`). Using a fixed key lets all future releases update in-place without losing logins or settings.
2. Trigger **Build Patched TikTok APK & Release** manually via `workflow_dispatch` with either:
   - `source_release_tag`: a draft GitHub Release tag holding your `.apk` / `.apks` / `.xapk`, or
   - `apk_url` (or repository variable `TIKTOK_APK_URL`).
3. Defaults build a slim `arm64-v8a` APK (`vi,en`, `xxhdpi`, Deflate 9 on DEX & `.so`, keeping TikTok Shop & PIPO checkout) and publish a GitHub Release with `SHA256SUMS.txt`.

## Build locally

Install current stable Rust via [rustup](https://rustup.rs/) and Android NDK r27+ (API 24+).

```sh
cargo test --locked
cargo build --release --locked -p tiktok-patcher
rustup target add aarch64-linux-android armv7-linux-androideabi
```

### Build `libtiktok_core.so` (Windows PowerShell)

```powershell
$env:ANDROID_NDK_HOME = "$env:LOCALAPPDATA\Android\Sdk\ndk\27.2.12479018"
$bin = "$env:ANDROID_NDK_HOME\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$bin\aarch64-linux-android24-clang.cmd"
$env:CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER = "$bin\armv7a-linux-androideabi24-clang.cmd"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = "-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --release -p tiktok-core --target aarch64-linux-android --target armv7-linux-androideabi
```

### Build `libtiktok_core.so` (Linux x86-64)

```sh
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/27.2.12479018"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android24-clang"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$bin/armv7a-linux-androideabi24-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --release -p tiktok-core --target aarch64-linux-android --target armv7-linux-androideabi
```

## Patch a local APK or `.apks` bundle

For split bundles (`.apks` / `.xapk`), prune splits first and merge with APKEditor:

```sh
python tools/select_splits.py TikTok_48.0.4.apks splits --slim --abi arm64-v8a --dpi xxhdpi --languages vi,en
java -Xmx4g -jar APKEditor.jar m -i splits -o merged.apk -clean-meta -extractNativeLibs true
./target/release/tiktok-patcher inspect merged.apk --patches all
./target/release/tiktok-patcher patch merged.apk output.apk --slim --abi arm64-v8a --patches all
```

- Slim mode (`--slim`) defaults to `--abi arm64-v8a`, trims unused face/mini-game assets and build metadata, compresses `classes*.dex`, eligible resources, and native `.so` libraries (when `android:extractNativeLibs="true"`), and keeps `resources.arsc` `Stored` with 4-byte alignment.
- Outputs use [APK Signature Scheme v2](https://source.android.com/docs/security/features/apksigning/v2) (Android 7.0+). Without `--key`, a persistent 32-byte P-256 key is created at `~/.tiktok-rust/signing.key`.

## Verification

Automated CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs on every push and PR:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --locked
python -m unittest tests/test_splits.py
python -B tests/verify.py # requires JAVA_HOME (JDK 17), ANDROID_HOME, and built ARM libraries
```

## License and attribution

GPL-3.0-only. See [LICENSE](LICENSE). Adapted from ReVanced TikTok patches and the [Kroune TikTok patches project](https://github.com/kroune/revanced-tiktok-patches) (`0b23529cee7a4d8d3b87db05f3f8f30f12daa664`). Independent project.
