//! Stream resources. Only the current DEX and its rewritten bytes are resident.
use crate::{
    axml,
    dex::{Dex, Links},
    patches::Plan,
    shim, sign,
};
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const CONFIG: &str = "assets/rust.cfg";
const MAX_DEX: u64 = 128 << 20;
const LIB: &str = "libtiktok_core.so";
const ABIS: [(&str, &str, u8, u8); 2] = [
    ("arm64-v8a", "aarch64-linux-android", 2, 183),
    ("armeabi-v7a", "armv7-linux-androideabi", 1, 40),
];
type Archive = ZipArchive<BufReader<File>>;
type Writer = ZipWriter<BufWriter<File>>;

#[derive(Clone, Copy)]
pub struct Layout<'a> {
    slim: bool,
    abi: Option<&'a str>,
}

impl<'a> Layout<'a> {
    pub fn new(slim: bool, abi: Option<&'a str>) -> Result<Self> {
        let abi = abi.or(slim.then_some("arm64-v8a"));
        if let Some(target) = abi {
            ensure!(
                ABIS.iter().any(|entry| entry.0 == target),
                "unsupported ABI {target}"
            );
        }
        Ok(Self { slim, abi })
    }

    fn deflate(self) -> SimpleFileOptions {
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(if self.slim { 9 } else { 6 }))
    }
}

// Keep res/, Kotlin builtins, service descriptors and legal notices intact.
// Native .so removals are verified via ELF DT_NEEDED to have zero kept dependents.
fn dispensable(name: &str) -> bool {
    matches!(
        name,
        "DebugProbesKt.bin"
            | "assets/model/ttfacemodel/tt_face_v11.1.model"
            | "assets/model/ttfaceattrmodel/tt_face_attribute_age_v2.0.model"
            | "assets/native_runtime_server/game/scripts/ttmg-core.js.zip"
            | "assets/ttlive_smooth_local.zip"
            | "assets/duet_default_layout.zip"
            | "assets/smooth.zip"
            | "assets/reshape.zip"
    ) || name.starts_with("assets/amgminigame/")
        || name.starts_with("assets/tiktok_live_link_mic_local/")
        || name.starts_with("assets/offline/tiktok_live_tt_live_lynx_match_component_container/")
        || name
            .strip_prefix("lib/")
            .and_then(|s| s.rsplit('/').next())
            .is_some_and(dispensable_native)
        || name.strip_prefix("META-INF/").is_some_and(|s| {
            !s.contains('/') && (s.ends_with(".version") || s.ends_with(".kotlin_module"))
        })
}

fn dispensable_native(lib: &str) -> bool {
    matches!(
        lib,
        // Live RTC broadcasting / co-host / P2P relay / C2PA upload signing
        "liblyrax.so"
            | "liblink_mic_sdk.so"
            | "libtt_c2pa_sdk.so"
            | "libavmdlp2pv2.so"
            // On-device Python / NumPy / OpenCV ML VMs inside Pitaya
            | "libpy-cv-numpycv.so"
            | "libpy-numpy.so"
            | "libpythonA.so"
            | "libBDMicroPythonVM.so"
            | "libBDPythonVM.so"
            | "libByteAINN.so"
            | "libByteAIDT.so"
            | "libTTNativeML.so"
            // CapCut / NLE video creation & editing studio
            | "libCutSameJni.so"
            | "libNLEEditorJni.so"
            | "libNLEMediaPublicJni.so"
            | "libNLEMediaRemoteJni.so"
            | "libNLEResourcesDAVJni.so"
            | "libNLETemplateModelJni.so"
            | "libDavinciResourceJni.so"
            | "liblens.so"
            | "libfastcv.so"
            | "libAGFX.so"
    )
}

fn compressible(name: &str) -> bool {
    !matches!(
        name.rsplit('.').next(),
        Some(
            "mp3"
                | "mp4"
                | "m4a"
                | "ogg"
                | "wav"
                | "webm"
                | "aac"
                | "webp"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "avif"
                | "ttf"
                | "otf"
                | "woff"
                | "woff2"
                | "zip"
                | "gz"
                | "zst"
                | "br"
        )
    )
}

fn number(name: &str) -> Option<usize> {
    let n = name.strip_prefix("classes")?.strip_suffix(".dex")?;
    if n.is_empty() {
        return Some(1);
    }
    let i = n.parse().ok()?;
    (i >= 2 && !n.starts_with(['0', '+'])).then_some(i)
}
fn dex_name(i: usize) -> String {
    if i == 1 {
        "classes.dex".into()
    } else {
        format!("classes{i}.dex")
    }
}
fn old_signature(name: &str) -> bool {
    name.strip_prefix("META-INF/").is_some_and(|s| {
        let s = s.to_ascii_uppercase();
        !s.contains('/')
            && (s == "MANIFEST.MF"
                || s.starts_with("SIG-")
                || [".SF", ".RSA", ".DSA", ".EC"]
                    .iter()
                    .any(|e| s.ends_with(e)))
    })
}
fn stored(align: u16) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .with_alignment(align)
}

fn read(zip: &mut Archive, name: &str, buf: &mut Vec<u8>, limit: u64) -> Result<()> {
    let f = zip
        .by_name(name)
        .with_context(|| format!("reading {name}"))?;
    let size = f.size();
    ensure!(size <= limit, "{name} exceeds {limit} bytes");
    buf.clear();
    buf.try_reserve_exact(size as usize + 1)?;
    f.take(size + 1).read_to_end(buf)?;
    ensure!(buf.len() as u64 == size, "incorrect size for {name}");
    Ok(())
}

fn resources(
    zip: &mut Archive,
    w: &mut Writer,
    arm_only: bool,
    layout: Layout,
    extract_native_libs: bool,
) -> Result<()> {
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let name = f.name();
        let native = name.starts_with("lib/") && name.ends_with(".so");
        if native {
            let abi = name.split('/').nth(1).context("invalid library path")?;
            if layout.abi.is_some_and(|target| target != abi)
                || (arm_only && !ABIS.iter().any(|entry| entry.0 == abi))
            {
                continue;
            }
        }
        if name == "AndroidManifest.xml"
            || number(name).is_some()
            || old_signature(name)
            || (layout.slim && dispensable(name))
        {
            continue;
        }
        ensure!(
            f.enclosed_name().is_some() && !name.contains('\\'),
            "unsafe archive path {name}"
        );
        // Compress .so libraries when Android extracts them on install; otherwise keep 16 KiB aligned Stored.
        // Assets opened through AssetManager.openFd need their original stored form.
        let options = if native {
            if extract_native_libs {
                if layout.slim {
                    layout.deflate()
                } else if f.compression() == CompressionMethod::Deflated {
                    w.raw_copy_file(f)?;
                    continue;
                } else {
                    stored(16384)
                }
            } else {
                stored(16384)
            }
        } else if name == "resources.arsc" {
            stored(4)
        } else if layout.slim
            && compressible(name)
            && (f.compression() == CompressionMethod::Deflated
                || name.starts_with("res/") && name.ends_with(".xml"))
        {
            layout.deflate()
        } else if f.compression() == CompressionMethod::Stored {
            stored(4)
        } else {
            w.raw_copy_file(f)?;
            continue;
        };
        w.start_file(name, options)?;
        let len = f.size();
        ensure!(
            io::copy(&mut (&mut f).take(len.saturating_add(1)), w)? == len,
            "invalid ZIP entry size"
        );
    }
    Ok(())
}

fn payload(
    zip: &Archive,
    w: &mut Writer,
    root: &Path,
    count: usize,
    config: &str,
    layout: Layout,
    extract_native_libs: bool,
) -> Result<()> {
    let has_libs = zip
        .file_names()
        .any(|s| s.starts_with("lib/") && s.ends_with(".so"));
    let mut n = 0;
    for (abi, target, class, machine) in ABIS {
        if layout.abi.is_some_and(|selected| selected != abi) {
            continue;
        }
        let prefix = format!("lib/{abi}/");
        if has_libs
            && !zip
                .file_names()
                .any(|s| s.starts_with(&prefix) && s.ends_with(".so"))
        {
            continue;
        }
        let path = root.join(target).join("release").join(LIB);
        println!("Including native libraries for {abi}");
        let mut file = File::open(&path)
            .with_context(|| format!("build the Android runtime at {}", path.display()))?;
        let mut header = [0; 20];
        file.read_exact(&mut header)?;
        ensure!(
            &header[..4] == b"\x7fELF"
                && header[4] == class
                && header[5] == 1
                && header[16..] == [3, 0, machine, 0],
            "bad {abi} ELF"
        );
        let lib_opts = if extract_native_libs && layout.slim {
            layout.deflate()
        } else {
            stored(16384)
        };
        w.start_file(format!("{prefix}{LIB}"), lib_opts)?;
        w.write_all(&header)?;
        io::copy(&mut file, w)?;
        n += 1;
    }
    ensure!(n > 0, "no supported ARM ABI in this APK");
    w.start_file(
        dex_name(count + 1),
        if layout.slim {
            layout.deflate()
        } else {
            stored(4)
        },
    )?;
    w.write_all(&shim::build())?;
    w.start_file(CONFIG, stored(4))?;
    w.write_all(config.as_bytes())?;
    Ok(())
}

fn transform(
    input: &Path,
    output: Option<File>,
    plan: &mut Plan,
    root: &Path,
    config: &str,
    key: &Path,
    layout: Layout,
) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(input)?))?;
    if let Some(target) = layout.abi {
        let mut native = zip
            .file_names()
            .filter(|n| n.starts_with("lib/") && n.ends_with(".so"))
            .peekable();
        ensure!(
            native.peek().is_none() || native.any(|n| n.split('/').nth(1) == Some(target)),
            "APK has no native libraries for requested ABI {target}"
        );
    }
    ensure!(
        !zip.file_names()
            .any(|n| n == CONFIG || n.ends_with("/libtiktok_core.so")),
        "APK already contains TikTok Rust"
    );
    let count = zip.file_names().filter_map(number).count();
    ensure!(count > 0, "no classes.dex");
    let mut buf = Vec::new();
    read(&mut zip, "AndroidManifest.xml", &mut buf, 16 << 20)?;
    let extract_native_libs = axml::patch(&mut buf, plan.has("google"))?;
    let mut writer = output.map(|o| ZipWriter::new(BufWriter::new(o)));
    if let Some(w) = &mut writer {
        w.start_file(
            "AndroidManifest.xml",
            if layout.slim {
                layout.deflate()
            } else {
                stored(4)
            },
        )?;
        w.write_all(&buf)?;
    }
    // Resolve the speed helper owner before editing other DEX files.
    if plan.needs_discovery() {
        for i in 1..=count {
            let name = dex_name(i);
            read(&mut zip, &name, &mut buf, MAX_DEX)?;
            let dex = Dex::parse(&buf)?;
            if dex.has_name("onFeedSpeedSelectedEvent")? {
                plan.discover(&dex)
                    .with_context(|| format!("discovery in {name}"))?;
                if !plan.needs_discovery() {
                    break;
                }
            }
        }
    }
    let mut links = Links::default();
    for i in 1..=count {
        let name = dex_name(i);
        read(&mut zip, &name, &mut buf, MAX_DEX)?;
        let d = Dex::parse(&buf).with_context(|| name.clone())?;
        let edits = plan.edits(&d).with_context(|| format!("matching {name}"))?;
        links.collect(&d, &edits)?;
        links
            .resolve(&d)
            .with_context(|| format!("linking {name}"))?;
        println!("{name}: {} edits", edits.len());
        if let Some(w) = &mut writer {
            w.start_file(&name, layout.deflate())?;
            if edits.is_empty() {
                w.write_all(&buf)?;
            } else {
                let new = d
                    .rewrite(edits)
                    .with_context(|| format!("rewriting {name}"))?;
                Dex::parse(&new)?.visit(|_| Ok(()))?;
                w.write_all(&new)?;
            }
        }
    }
    plan.report();
    plan.verify()?;
    links.resolve(&Dex::parse(&shim::build())?)?;
    // A helper may have been declared before the DEX containing its caller.
    for i in 1..=count {
        if links.is_empty() {
            break;
        }
        let name = dex_name(i);
        read(&mut zip, &name, &mut buf, MAX_DEX)?;
        links.resolve(&Dex::parse(&buf)?)?;
    }
    links.verify()?;
    drop(buf);
    if let Some(mut w) = writer {
        if plan.native() {
            payload(
                &zip,
                &mut w,
                root,
                count,
                config,
                layout,
                extract_native_libs,
            )?;
        }
        resources(&mut zip, &mut w, plan.native(), layout, extract_native_libs)?;
        let mut file = w.finish()?.into_inner().map_err(|e| e.into_error())?;
        sign::sign(&mut file, key).map_err(|e| anyhow::anyhow!("APK signing failed: {e}"))?;
        file.sync_all()?;
    }
    Ok(())
}

pub fn run(
    input: &Path,
    output: Option<&Path>,
    plan: &mut Plan,
    root: &Path,
    config: &str,
    key: &Path,
    layout: Layout,
) -> Result<()> {
    let Some(dest) = output else {
        return transform(input, None, plan, root, config, key, layout);
    };
    ensure!(dest != key, "key and APK paths must differ");
    let file = File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .open(dest)
        .with_context(|| format!("creating {} (output must be new)", dest.display()))?;
    if let Err(err) = transform(input, Some(file), plan, root, config, key, layout) {
        fs::remove_file(dest).context("cleaning up incomplete output")?;
        return Err(err);
    }
    println!("Signed {}", dest.display());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slim_removes_only_reviewed_assets_and_metadata() {
        for name in [
            "DebugProbesKt.bin",
            "META-INF/androidx.activity.version",
            "assets/model/ttfacemodel/tt_face_v11.1.model",
            "assets/amgminigame/agame-core.js",
            "lib/arm64-v8a/liblyrax.so",
            "lib/arm64-v8a/libpy-cv-numpycv.so",
            "lib/arm64-v8a/libNLEEditorJni.so",
        ] {
            assert!(dispensable(name), "{name}");
        }
        for name in [
            "res/raw/ar.model",
            "assets/model/player.model",
            "META-INF/LICENSE",
            "META-INF/services/x",
            "kotlin/kotlin.kotlin_builtins",
            "assets/lynx_core.js",
            "lib/arm64-v8a/libaudioeffect.so",
            "lib/arm64-v8a/libttmplayer.so",
            "lib/arm64-v8a/libv8_libfull.cr.so",
            "lib/arm64-v8a/libAndroidPitayaCore.so",
        ] {
            assert!(!dispensable(name), "{name}");
        }
    }

    #[test]
    fn slim_defaults_to_arm64_and_rejects_unsupported_targets() {
        assert_eq!(Layout::new(true, None).unwrap().abi, Some("arm64-v8a"));
        assert_eq!(Layout::new(false, None).unwrap().abi, None);
        assert_eq!(
            Layout::new(true, Some("armeabi-v7a")).unwrap().abi,
            Some("armeabi-v7a")
        );
        assert!(Layout::new(false, Some("x86")).is_err());
    }
    #[test]
    fn preserve_metadata_and_drop_signatures() {
        assert!(old_signature("META-INF/CERT.RSA"));
        assert!(old_signature("META-INF/RELEASE.SF"));
        assert!(!old_signature("META-INF/services/x"));
        assert_eq!(number("classes.dex"), Some(1));
        assert_eq!(number("classes19.dex"), Some(19));
        assert_eq!(number("classes01.dex"), None);
        assert_eq!(number("assets/classes2.dex"), None);
    }
}
