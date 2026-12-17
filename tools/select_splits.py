"""Stage a fresh APKEditor input directory from an APKS/XAPK bundle."""
import argparse
import re
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

# Only reviewed on-demand features unneeded for watching TikTok & TikTok Shop checkout.
# Keep player/search, fonts, V8/Pitaya, Shop/PIPO checkout (df_pipo_bnpl), location, and live CMAF.
OPTIONAL = {
    "df_camera_biz", "df_ccdc_impl_ocr", "df_im_bootfinish", "df_kakao",
    "df_kids_mode", "df_line", "df_line_nonus", "df_live_cast",
    "df_live_p2p", "df_live_quic", "df_live_rtmglobal", "df_music_dsp",
    "df_oppo_hyperboost", "df_player_optional", "df_ship", "df_social_fi",
    "df_wallpaper_main", "df_game",
}
ABIS = {"arm64_v8a", "armeabi_v7a", "armeabi", "x86", "x86_64", "riscv64"}
DENSITIES = {"ldpi", "mdpi", "tvdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"}


@dataclass
class Split:
    name: str
    owner: str = "base"
    on_demand: bool = False
    deps: set = field(default_factory=set)
    requires: set = field(default_factory=set)
    provides: set = field(default_factory=set)
    identity: tuple = ()


def parse(xml):
    root = {}
    deps = set()
    fused = set()
    delivery = set()
    stack = []
    metadata = ""
    for line in xml.splitlines():
        indent = len(line) - len(line.lstrip())
        line = line.strip()
        if line.startswith("E: "):
            while stack and stack[-1][0] >= indent:
                stack.pop()
            tag = line.split()[1]
            stack.append((indent, tag))
            if tag == "meta-data":
                metadata = ""
            if [s[1] for s in stack[:-1]] == ["manifest", "dist:module", "dist:delivery"]:
                delivery.add(tag)
        elif line.startswith("A: ") and stack:
            key, _, value = line[3:].partition("=")
            key = key.split("(")[0].removeprefix("android:")
            value = value.split('"')[1] if value.startswith('"') else value.strip()
            tag = stack[-1][1]
            if tag == "manifest":
                root[key] = value
            elif tag == "uses-split" and key == "name":
                deps.add(value)
            elif tag == "meta-data":
                if key == "name":
                    metadata = value
                elif key == "value" and metadata == "com.android.dynamic.apk.fused.modules":
                    fused.update(value.split(","))
    if root.get("package") not in {"com.ss.android.ugc.trill", "com.zhiliaoapp.musically"} or not root.get("versionCode"):
        raise ValueError("Invalid TikTok split manifest")
    name = root.get("split", "base")
    if not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", name):
        raise ValueError(f"Invalid split ID {name!r}")
    feature = root.get("isFeatureSplit", "").endswith(("0xffffffff", "0x1"))
    part = Split(name, root.get("configForSplit") or "base",
                 feature and delivery == {"dist:on-demand"}, deps)
    part.identity = root["package"], root["versionCode"]
    part.requires.update(filter(None, root.get("requiredSplitTypes", "").split(",")))
    part.provides.update(filter(None, root.get("splitTypes", "").split(",")))
    if name == "base":
        # Already fused modules need no additional APK.
        part.deps.difference_update(fused)
    # libttpreload.so in the QUIC module also needs libttmcmaf.so.
    if name == "df_live_quic":
        part.deps.add("df_live_cmaf")
    return part


def select(parts, abi, dpi, languages):
    abi = abi.replace("-", "_")
    langs = {s.strip().lower() for s in languages.split(",")}
    if not all(re.fullmatch("[a-z]{2,3}", s) for s in langs):
        raise ValueError("Use comma-separated language codes such as vi,en")
    required = {"base", "df_a_dex", "config." + abi, "config." + dpi}
    if required - parts.keys():
        raise ValueError(f"Missing required splits: {sorted(required - parts.keys())}")
    keep = set()
    configs = {}
    for name, part in parts.items():
        if name in OPTIONAL and part.on_demand:
            continue
        if name.startswith("config.") or ".config." in name:
            if part.owner not in parts:
                raise ValueError(f"Missing parent of {name}")
            qualifier = name.rsplit("config.", 1)[1]
            if qualifier in ABIS and qualifier != abi:
                continue
            if qualifier in DENSITIES and qualifier != dpi:
                continue
            lang = re.fullmatch(r"([a-z]{2,3})(?:[-_]r?[A-Z]{2})?", qualifier)
            if lang and lang[1] not in langs:
                continue
            configs.setdefault(part.owner, set()).add(name)
        else:
            keep.add(name)

    # Follow uses-split transitively, including configurations of restored modules.
    while True:
        previous = len(keep)
        for name in tuple(keep):
            keep.update(parts[name].deps)
            keep.update(configs.get(name, ()))
        if keep - parts.keys():
            raise ValueError(f"Missing dependencies: {sorted(keep - parts.keys())}")
        if len(keep) == previous:
            break
    provided = set().union(*(parts[n].provides for n in keep))
    missing = set().union(*(parts[n].requires for n in keep)) - provided
    if missing:
        raise ValueError(f"Missing required split types: {sorted(missing)}")
    return keep


def stage(bundle, output, args):
    with ZipFile(bundle) as archive, TemporaryDirectory(dir=output.parent) as tmp:
        if "AndroidManifest.xml" in archive.namelist():
            print("Standalone APK, skipping bundle selection")
            return
        files, parts = {}, {}
        for i, entry in enumerate(archive.infolist()):
            if not entry.filename.lower().endswith(".apk"):
                continue
            path = Path(tmp) / f"{i}.apk"
            with archive.open(entry) as src, path.open("wb") as dest:
                shutil.copyfileobj(src, dest, 65536)
            xml = subprocess.check_output([args.aapt, "dump", "xmltree", path, "AndroidManifest.xml"])
            part = parse(xml.decode("utf-8", "replace"))
            if part.name in parts:
                raise ValueError(f"Duplicate split {part.name}")
            files[part.name] = path
            parts[part.name] = part
        if "base" not in parts or len({p.identity for p in parts.values()}) != 1:
            raise ValueError("Expected one matching package and version including base.apk")
        keep = select(parts, args.abi, args.dpi, args.languages) if args.slim else set(parts)
        output.mkdir()
        for name in sorted(keep):
            dest = "base.apk" if name == "base" else f"split_{name}.apk"
            files[name].rename(output / dest)
        skipped = files.keys() - keep
        size = sum(files[n].stat().st_size for n in skipped)
        print(f"Selected {len(keep)}/{len(parts)} APKs, skipped {size / 2**20:.2f} MiB before merge")
        print("Excluded:", ", ".join(sorted(skipped)) or "none")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--slim", action="store_true")
    parser.add_argument("--abi", default="arm64-v8a", choices=["arm64-v8a", "armeabi-v7a"])
    parser.add_argument("--dpi", default="xxhdpi", choices=sorted(DENSITIES))
    parser.add_argument("--languages", default="vi,en")
    parser.add_argument("--aapt", default="aapt")
    args = parser.parse_args()
    stage(args.bundle, args.output, args)
