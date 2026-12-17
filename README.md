# TikTok_Rust

A standalone Rust APK patcher and Android JNI runtime derived from the TikTok-specific [ReVanced patch set](https://github.com/kroune/revanced-tiktok-patches/tree/0b23529cee7a4d8d3b87db05f3f8f30f12daa664). The CLI reads, modifies, packages and signs APKs on the host. It has no Java, Gradle, smali, ReVanced CLI or external signing-tool dependency.

**Compatibility is experimental.** The fingerprints target `com.zhiliaoapp.musically` 48.1.3. Verification so far uses a synthetic APK with compiled matching methods. A real TikTok installation, ART verification, account sign-in and on-device behavior remain unverified. This repository contains no TikTok APK, private signing key or prebuilt libraries.

## Build

Use current stable Rust on a 64-bit host. Install Rust with [rustup](https://rustup.rs/). On Windows use the MSVC C++ build tools or Rust's GNU toolchain. On Linux install your distribution's C compiler and linker (for example `build-essential` on Debian). Run the commands from the workspace root.

```sh
cargo test --locked
cargo build --release --locked
rustup target add aarch64-linux-android armv7-linux-androideabi
```

The host build produces `target/release/tiktok-patcher` (`.exe` on Windows). Build the Android payload separately with the [Android NDK](https://developer.android.com/ndk/guides/other_build_systems). The examples use NDK r27c and target API 24. Change the NDK path to your installation. The ARM64 flags request [16 KiB ELF segment alignment](https://developer.android.com/guide/practices/page-sizes).

### Windows PowerShell

```powershell
$env:ANDROID_NDK_HOME = "$env:LOCALAPPDATA\Android\Sdk\ndk\27.2.12479018"
$bin = "$env:ANDROID_NDK_HOME\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$bin\aarch64-linux-android24-clang.cmd"
$env:CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER = "$bin\armv7a-linux-androideabi24-clang.cmd"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = "-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --release -p tiktok-core --target aarch64-linux-android --target armv7-linux-androideabi
```

### Linux x86-64

```sh
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/27.2.12479018"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android24-clang"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$bin/armv7a-linux-androideabi24-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --release -p tiktok-core --target aarch64-linux-android --target armv7-linux-androideabi
```

## Patch a local APK

Use a complete standalone APK you have permission to modify. A split set, an app bundle and a base APK missing its required splits are unsuitable.

```sh
./target/release/tiktok-patcher inspect input.apk
./target/release/tiktok-patcher patch input.apk patched.apk --slim
./target/release/tiktok-patcher patch input.apk custom.apk --patches feed,downloads,share --slim
```

On Windows add `.exe` to the executable name. `inspect` checks the manifest and reports selected fingerprints without producing output. Only `patch` exercises the writer, loads native payloads and signs the APK. A missing required fingerprint fails the selected group. Output must be a new file.

| Patch | Default | Effect |
| --- | --- | --- |
| `feed` | Yes | Filters feed and following lists using cached in-memory settings. Ads and promotional music are hidden by default. Live, Shop, Story, photo posts and inclusive like/view ranges are configurable (Shop stays visible by default for ordering). |
| `downloads` | Yes | Changes sharing restrictions, watermark preference and download directory. Defaults to `DCIM/TikTok`. |
| `settings` | Yes | Adds **TikTok Rust settings** to the root settings view. Tap **Save settings** to persist and refresh cached settings. Included automatically by feed and downloads. |
| `share` | Yes | Removes query strings from web URLs in shared text, preserving fragments. |
| `speed` | Yes | Enables speed controls and restores the saved speed with the current multiplier. |
| `login` | Yes | Disables the two client-side forced-login checks. Server-side account requirements still apply. |
| `google` | Yes | Edits binary manifest metadata and redirects sign-in when [ReVanced GmsCore](https://github.com/ReVanced/GmsCore) can resolve the intent. |
| `spen` | Yes | Samsung S Pen controls on `MainActivity` (1x press = next video, 2x press = previous video, hold while hovering or swipe-left Air Action = open creator profile). Toggleable in Settings. |

Supports both TikTok Global (`com.zhiliaoapp.musically`) and TikTok Asia (`com.ss.android.ugc.trill`).

### Slim builds

For a standalone APK, use `tiktok-patcher patch input.apk output.apk --slim`. Slim mode defaults to `--abi arm64-v8a`, trims unused face/mini-game assets and build metadata, and compresses DEX, eligible resources, and native `.so` libraries (when `android:extractNativeLibs="true"` in the manifest) using Deflate level 9. When `extractNativeLibs` is false or unset, native libraries remain `Stored` with 16 KiB ZIP alignment. `resources.arsc` always remains `Stored` with 4-byte alignment.

For bundles, prune **before** merging:

```sh
python tools/select_splits.py TikTok_48.0.4.apks splits --slim --abi arm64-v8a --dpi xxhdpi --languages vi,en
java -Xmx4g -jar APKEditor.jar m -i splits -o merged.apk -clean-meta -extractNativeLibs true
./target/release/tiktok-patcher patch merged.apk output.apk --slim --abi arm64-v8a
```

The selector keeps viewing, search, playback, fonts, V8/Pitaya, TikTok Shop & PIPO checkout (`df_pipo_bnpl`), location, and `df_live_cmaf`, while pruning on-demand bloat (camera studio, AR/EffectCreator/mini-games in `df_ship`, card OCR, live casting/P2P/QUIC, IM preloader, Kakao/Line, kids mode, wallpaper, OPPO HyperBoost).

### Runtime and signing

- The CLI looks for `<root>/<rust-target>/release/libtiktok_core.so`. Set `--runtime <root>` to override `CARGO_TARGET_DIR` or its default `target`. A selection limited to `login` needs no runtime.
- Outputs use [APK Signature Scheme v2](https://source.android.com/docs/security/features/apksigning/v2) only. Use Android 7.0 or later. A raw 32-byte P-256 signing key is created on first use at `~/.tiktok-rust/signing.key` or the path supplied with `--key`.
- The APK writer uses standard ZIP32. Keep the original input.

## How it works

`tiktok-patcher` streams resources, reuses an input buffer across DEX files and borrows slices for DEX tables and binary XML. The writer merges sorted IDs, rewrites references, relocates code, validates injected cross-DEX targets before signing, and recalculates DEX hashes.

`tiktok-core` uses Rust with `jni-sys`, caches preferences in memory to avoid hot-path `SharedPreferences` JNI calls, and hoists JNI method/field IDs outside per-video feed loops. The patcher builds a minimal DEX shim (`Lrust/H;`) in Rust with no separate Java runtime extension.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --locked
```

For the optional end-to-end test, first build the release CLI and both Android libraries. Set `JAVA_HOME` to JDK 17 and `ANDROID_HOME` to an SDK with platform 34 and build-tools 34.0.0. Run `python -B tests/verify.py` with Python 3.9+. These extra tools generate independent test inputs and inspect results. The test compiles synthetic Java classes, patches an APK with a 32 MiB asset, checks DEX disassembly, manifest changes, ZIP integrity, native alignment and v2 signing, then exercises reduced Manager input. To generate a standalone benchmark fixture use `python tests/fixture.py sample.apk`.

## License and attribution

GPL-3.0-only. See [LICENSE](LICENSE). This port adapts the TikTok patches and extensions by ReVanced contributors and the [Kroune TikTok patches project](https://github.com/kroune/revanced-tiktok-patches), revision `0b23529cee7a4d8d3b87db05f3f8f30f12daa664`. This is an independent project.
