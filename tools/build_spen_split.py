"""Build a tiny Samsung S Pen Remote Actions feature split to merge into TikTok."""
import argparse
import re
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

REMOTE_ACTIONS_XML = """<?xml version="1.0" encoding="utf-8"?>
<remote-actions version="1.2">
    <action
        id="tiktok_rust_spen_next"
        label="@string/tiktok_rust_spen_next"
        priority="1"
        trigger_key="PAGE_DOWN">
        <preference name="gesture" value="click" />
        <preference name="button_only" value="true" />
    </action>
    <action
        id="tiktok_rust_spen_prev"
        label="@string/tiktok_rust_spen_prev"
        priority="2"
        trigger_key="PAGE_UP">
        <preference name="gesture" value="double_click" />
        <preference name="button_only" value="true" />
    </action>
    <action
        id="tiktok_rust_spen_profile"
        label="@string/tiktok_rust_spen_profile"
        priority="3"
        trigger_key="F10">
        <preference name="gesture" value="swipe_left" />
    </action>
</remote-actions>
"""

STRINGS_XML = """<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="tiktok_rust_spen_next">Next video</string>
    <string name="tiktok_rust_spen_prev">Previous video</string>
    <string name="tiktok_rust_spen_profile">Open creator profile</string>
</resources>
"""


def base_identity(aapt: str, base_apk: Path) -> tuple[str, int]:
    xml = subprocess.check_output(
        [aapt, "dump", "xmltree", str(base_apk), "AndroidManifest.xml"],
        text=True,
        errors="replace",
    )
    pkg = re.search(r'A:\s+package="([^"]+)"', xml)
    vc = re.search(r"A:\s+android:versionCode\([^)]+\)=\(type 0x10\)(0x[0-9a-fA-F]+|\d+)", xml)
    if not pkg or not vc:
        raise ValueError("Could not read package/versionCode from base.apk")
    return pkg.group(1), int(vc.group(1), 0)


def build_split(aapt: str, aapt2: str, android_jar: Path, base_apk: Path, out_apk: Path) -> None:
    package, version_code = base_identity(aapt, base_apk)
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        res = root / "res"
        (res / "xml").mkdir(parents=True)
        (res / "values").mkdir(parents=True)
        (res / "xml" / "tiktok_rust_spen_actions.xml").write_text(
            REMOTE_ACTIONS_XML, encoding="utf-8"
        )
        (res / "values" / "strings.xml").write_text(STRINGS_XML, encoding="utf-8")

        manifest = root / "AndroidManifest.xml"
        manifest.write_text(
            f"""<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{package}"
    android:versionCode="{version_code}"
    android:isFeatureSplit="true"
    split="spen_remote">
    <application>
        <activity android:name="com.ss.android.ugc.aweme.main.MainActivity">
            <intent-filter>
                <action android:name="com.samsung.android.support.REMOTE_ACTION" />
            </intent-filter>
            <meta-data
                android:name="com.samsung.android.support.REMOTE_ACTION"
                android:resource="@xml/tiktok_rust_spen_actions" />
        </activity>
    </application>
</manifest>
""",
            encoding="utf-8",
        )
        compiled = root / "compiled.zip"
        subprocess.check_call([aapt2, "compile", "--dir", str(res), "-o", str(compiled)])
        subprocess.check_call(
            [
                aapt2,
                "link",
                "-I",
                str(android_jar),
                "--manifest",
                str(manifest),
                "--package-id",
                "0x80",
                "--allow-reserved-package-id",
                "-o",
                str(out_apk),
                str(compiled),
            ]
        )


def verify_merged(aapt: str, merged_apk: Path) -> None:
    xml = subprocess.check_output(
        [aapt, "dump", "xmltree", str(merged_apk), "AndroidManifest.xml"],
        text=True,
        errors="replace",
    )
    activities = re.findall(
        r'A:\s+android:name\([^)]+\)="com\.ss\.android\.ugc\.aweme\.main\.MainActivity"', xml
    )
    remote = re.findall(r'"com\.samsung\.android\.support\.REMOTE_ACTION"', xml)
    if len(activities) != 1:
        raise RuntimeError(
            f"Expected exactly 1 MainActivity entry after merge, found {len(activities)}"
        )
    if len(remote) < 2:
        raise RuntimeError(
            f"Expected REMOTE_ACTION intent-filter + meta-data after merge, found {len(remote)}"
        )
    print("Verified Samsung REMOTE_ACTION merged cleanly into MainActivity.")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("build")
    b.add_argument("--aapt", required=True)
    b.add_argument("--aapt2", required=True)
    b.add_argument("--android-jar", required=True, type=Path)
    b.add_argument("--base", required=True, type=Path)
    b.add_argument("--out", required=True, type=Path)

    v = sub.add_parser("verify")
    v.add_argument("--aapt", required=True)
    v.add_argument("--apk", required=True, type=Path)

    args = parser.parse_args()
    if args.cmd == "build":
        build_split(args.aapt, args.aapt2, args.android_jar, args.base, args.out)
    else:
        verify_merged(args.aapt, args.apk)
    return 0


if __name__ == "__main__":
    sys.exit(main())
