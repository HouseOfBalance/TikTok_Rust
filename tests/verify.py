"""Run from the repository root after building both ARM libraries and the release CLI."""
import os
import struct
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from fixture import build

EXE = ".exe" if os.name == "nt" else ""
CLI = Path("target/release") / ("tiktok-patcher" + EXE)
TOOLS = Path(os.environ["ANDROID_HOME"]) / "build-tools/34.0.0"
JAVA = Path(os.environ["JAVA_HOME"]) / "bin" / ("java" + EXE)


def run(*args):
    return subprocess.check_output(args, text=True, errors="replace")


def verify(root, source):
    output = root / "patched.apk"
    key = root / "local.key"
    args = ["--patches", "all", "--sim", "vn", "45201", "Sample"]
    print(run(CLI, "inspect", source, *args))
    print(run(CLI, "patch", source, output, "--key", key, *args))
    result = run(JAVA, "-jar", TOOLS / "lib/apksigner.jar", "verify", "--verbose", output)
    assert "Verified using v2 scheme (APK Signature Scheme v2): true" in result
    run(TOOLS / ("zipalign" + EXE), "-c", "-p", "4", output)
    xml = run(TOOLS / ("aapt" + EXE), "dump", "xmltree", output, "AndroidManifest.xml")
    assert "app.revanced.android.gms.SPOOFED_PACKAGE_NAME" in xml
    assert "d79f7cb8509a5e7e71c4f2afcfb75ea8c87177ca" in xml
    assert "fixture.original" in xml
    with ZipFile(output) as apk, ZipFile(source) as original, output.open("rb") as raw:
        assert apk.testzip() is None
        for name in ("assets/stream.bin", "assets/decompressed.txt"):
            assert apk.getinfo(name).CRC == original.getinfo(name).CRC
        assert b"country=vn\noperator=45201\ncarrier=Sample" in apk.read("assets/rust.cfg")
        for abi in ("arm64-v8a", "armeabi-v7a"):
            lib = apk.getinfo(f"lib/{abi}/libtiktok_core.so")
            raw.seek(lib.header_offset + 26)
            start = lib.header_offset + 30 + sum(struct.unpack("<HH", raw.read(4)))
            assert start % 16384 == 0 and lib.compress_type == 0
            assert b"Java_rust_H_onClick" in apk.read(lib)
        for name in ("classes.dex", "classes2.dex"):
            apk.extract(name, root)
    dump = lambda filename: run(TOOLS / ("dexdump" + EXE), "-d", root / filename)
    body = dump("classes.dex")
    for method in ("country", "operator", "carrier", "sanitize", "feed", "follow", "wrap",
                   "init", "getSpeed", "speed", "watermark", "path", "restoreClear",
                   "clear", "redirect", "context"):
        assert f"Lrust/H;.{method}:" in body, method
    assert "loadLibrary" in dump("classes2.dex")

    # A Manager APK exposes only a subset to the JVM patcher. Only the originals
    # should be consumed here. A bogus visible DEX makes that distinction observable.
    manager = root / "reduced.apk"
    with ZipFile(source) as original, ZipFile(manager, "w") as reduced:
        reduced.writestr("AndroidManifest.xml", original.read("AndroidManifest.xml"))
        reduced.writestr("classes.dex", b"not the original")
        reduced.writestr("assets/revanced/dex/classes.dex", original.read("classes.dex"))
        reduced.writestr("META-INF/OLD.RSA", b"obsolete")
    restored = root / "restored.apk"
    run(CLI, "patch", manager, restored, "--key", key, "--patches", "login,seekbar")
    with ZipFile(restored) as apk:
        assert set(apk.namelist()) == {"AndroidManifest.xml", "classes.dex"}
        assert apk.read("classes.dex").startswith(b"dex\n")
    print("Verified both APK layouts, v2 signing, resource integrity, bridge calls and ARM alignment.")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        root = Path(temp)
        source = root / "sample.apk"
        build(root, source)
        verify(root, source)
