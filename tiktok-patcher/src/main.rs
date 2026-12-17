mod apk;
mod axml;
mod dex;
mod patches;
mod shim;
mod sign;
use anyhow::{bail, ensure, Context, Result};
use patches::Plan;
use std::{env, path::PathBuf};

const DEFAULT: &str = "feed,downloads,login,google,speed,share,settings";
const HELP: &str = "tiktok-patcher inspect INPUT.apk [OPTIONS]
tiktok-patcher patch INPUT.apk OUTPUT.apk [OPTIONS]

  --patches LIST    Comma-separated selection, or all
  --slim            Trim optional assets, use Deflate 9 and default to arm64-v8a
  --abi ABI         Keep one ABI (arm64-v8a or armeabi-v7a)
  --runtime PATH    Cargo target directory with Android builds (default target)
  --key PATH        Persistent raw P-256 key (created if missing)
  --sim ISO MCCMNC NAME  Include SIM patch, e.g. --sim us 310160 T-Mobile

Defaults to feed,downloads,login,google,speed,share,settings.
Optional patches are sim,clear,seekbar. Output must be a new file.";

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    if matches!(cmd.as_str(), "" | "-h" | "--help") {
        println!("{HELP}");
        return Ok(());
    }
    ensure!(matches!(cmd.as_str(), "patch" | "inspect"), "{HELP}");
    let input = PathBuf::from(args.next().context(HELP)?);
    let dest = if cmd == "patch" {
        Some(PathBuf::from(args.next().context(HELP)?))
    } else {
        None
    };
    let mut groups = DEFAULT.to_owned();
    let mut root =
        PathBuf::from(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()));
    let mut key = None;
    let mut sim = None;
    let mut slim = false;
    let mut abi = None;
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .with_context(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--slim" => slim = true,
            "--abi" => abi = Some(value()?),
            "--patches" => groups = value()?,
            "--runtime" => root = PathBuf::from(value()?),
            "--key" => key = Some(PathBuf::from(value()?)),
            "--sim" => sim = Some([value()?, value()?, value()?]),
            _ => bail!("unknown argument {flag}\n{HELP}"),
        }
    }
    if groups == "all" {
        groups = "feed,downloads,login,google,speed,share,sim,settings,clear,seekbar".into();
    }
    if sim.is_some() {
        groups.push_str(",sim");
    }
    let mut plan = Plan::new(&groups)?;
    let mut config = String::new();
    for (patch, setting) in [
        ("feed", "feed"),
        ("downloads", "download"),
        ("share", "share"),
    ] {
        if plan.has(patch) {
            config.push_str(setting);
            config.push_str("=1\n");
        }
    }
    if plan.has("sim") {
        let [iso, code, name] =
            sim.unwrap_or_else(|| ["us".into(), "310160".into(), "T-Mobile".into()]);
        ensure!(
            iso.len() == 2 && iso.bytes().all(|b| b.is_ascii_lowercase()),
            "use a two-letter lowercase ISO"
        );
        ensure!(
            (5..=6).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit()),
            "expected five or six MCC/MNC digits"
        );
        ensure!(
            (1..=32).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b)),
            "invalid operator name"
        );
        config.push_str(&format!("country={iso}\noperator={code}\ncarrier={name}\n"));
    }
    let key = key
        .or_else(|| env::home_dir().map(|p| p.join(".tiktok-rust/signing.key")))
        .context("specify --key")?;
    let layout = apk::Layout::new(slim, abi.as_deref())?;
    apk::run(
        &input,
        dest.as_deref(),
        &mut plan,
        &root,
        &config,
        &key,
        layout,
    )
}
