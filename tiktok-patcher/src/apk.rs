//! Stream resources. Only the current DEX and its rewritten bytes are resident.
use crate::{axml, dex::Dex, patches::Plan, shim, sign};
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const HIDDEN: &str = "assets/revanced/dex/";
const CONFIG: &str = "assets/rust.cfg";
const MAX_DEX: u64 = 128 << 20;
const LIB: &str = "libtiktok_core.so";
const ABIS: [(&str, &str, u8, u8); 2] = [
    ("arm64-v8a", "aarch64-linux-android", 2, 183),
    ("armeabi-v7a", "armv7-linux-androideabi", 1, 40),
];
type Archive = ZipArchive<BufReader<File>>;
type Writer = ZipWriter<BufWriter<File>>;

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

fn resources(zip: &mut Archive, w: &mut Writer, arm_only: bool) -> Result<()> {
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let name = f.name();
        if arm_only && name.starts_with("lib/") && name.ends_with(".so") {
            let abi = name.split('/').nth(1).context("invalid library path")?;
            if !ABIS.iter().any(|entry| entry.0 == abi) {
                continue;
            }
        }
        if name == "AndroidManifest.xml"
            || number(name).is_some()
            || name.starts_with(HIDDEN)
            || old_signature(name)
        {
            continue;
        }
        ensure!(
            f.enclosed_name().is_some() && !name.contains('\\'),
            "unsafe archive path {name}"
        );
        if f.compression() == CompressionMethod::Stored || name == "resources.arsc" {
            let align = if name.starts_with("lib/") && name.ends_with(".so") {
                16384
            } else {
                4
            };
            w.start_file(name, stored(align))?;
            let len = f.size();
            ensure!(
                io::copy(&mut (&mut f).take(len + 1), w)? == len,
                "invalid stored entry size"
            );
        } else {
            w.raw_copy_file(f)?;
        }
    }
    Ok(())
}

fn payload(zip: &Archive, w: &mut Writer, root: &Path, count: usize, config: &str) -> Result<()> {
    let has_libs = zip
        .file_names()
        .any(|s| s.starts_with("lib/") && s.ends_with(".so"));
    let mut n = 0;
    for (abi, target, class, machine) in ABIS {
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
        w.start_file(format!("{prefix}{LIB}"), stored(16384))?;
        w.write_all(&header)?;
        io::copy(&mut file, w)?;
        n += 1;
    }
    ensure!(n > 0, "no supported ARM ABI in this APK");
    w.start_file(dex_name(count + 1), stored(4))?;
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
) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(input)?))?;
    ensure!(
        !zip.file_names()
            .any(|n| n == CONFIG || n.ends_with("/libtiktok_core.so")),
        "APK already contains TikTok Rust"
    );
    let manager = zip
        .file_names()
        .any(|n| n.starts_with(HIDDEN) && n.ends_with(".dex"));
    let prefix = if manager { HIDDEN } else { "" };
    let count = zip
        .file_names()
        .filter_map(|n| number(n.strip_prefix(prefix)?))
        .count();
    ensure!(count > 0, "no classes.dex");
    if manager {
        println!("Restoring original Manager DEX set");
    }
    let mut buf = Vec::new();
    read(&mut zip, "AndroidManifest.xml", &mut buf, 16 << 20)?;
    axml::patch(&mut buf, plan.has("google"))?;
    let mut writer = output.map(|o| ZipWriter::new(BufWriter::new(o)));
    if let Some(w) = &mut writer {
        w.start_file("AndroidManifest.xml", stored(4))?;
        w.write_all(&buf)?;
    }
    // Clear events can be defined in a different DEX from the renderer.
    // Speed selection and rendering share one class, so default runs need one pass.
    if plan.has("clear") {
        for i in 1..=count {
            let name = format!("{prefix}{}", dex_name(i));
            read(&mut zip, &name, &mut buf, MAX_DEX)?;
            let dex = Dex::parse(&buf)?;
            if dex.has_name("onClearModeEvent")? {
                plan.discover(&dex)
                    .with_context(|| format!("discovery in {name}"))?;
            }
        }
    }
    for i in 1..=count {
        let name = dex_name(i);
        read(&mut zip, &format!("{prefix}{name}"), &mut buf, MAX_DEX)?;
        let d = Dex::parse(&buf).with_context(|| name.clone())?;
        if plan.has("speed") && d.has_name("onFeedSpeedSelectedEvent")? {
            plan.discover(&d)
                .with_context(|| format!("discovery in {name}"))?;
        }
        let edits = plan.edits(&d).with_context(|| format!("matching {name}"))?;
        println!("{name}: {} edits", edits.len());
        if let Some(w) = &mut writer {
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(6));
            w.start_file(&name, options)?;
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
    drop(buf);
    plan.report();
    plan.verify()?;
    if let Some(mut w) = writer {
        if plan.native() {
            payload(&zip, &mut w, root, count, config)?;
        }
        resources(&mut zip, &mut w, plan.native())?;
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
) -> Result<()> {
    let Some(dest) = output else {
        return transform(input, None, plan, root, config, key);
    };
    ensure!(dest != key, "key and APK paths must differ");
    let file = File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .open(dest)
        .with_context(|| format!("creating {} (output must be new)", dest.display()))?;
    if let Err(err) = transform(input, Some(file), plan, root, config, key) {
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
