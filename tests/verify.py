"""Run from the repository root after building both ARM libraries and the release CLI."""
import hashlib
import os
import struct
import subprocess
import zlib
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile

from fixture import build

EXE = ".exe" if os.name == "nt" else ""
CLI = Path("target/release") / ("tiktok-patcher" + EXE)
TOOLS = Path(os.environ["ANDROID_HOME"]) / "build-tools/34.0.0"
JAVA = Path(os.environ["JAVA_HOME"]) / "bin" / ("java" + EXE)


def run(*args):
    return subprocess.check_output(args, text=True, errors="replace")


def verify_invalid_dispatch(root, source):
    # A real method_id alone is insufficient. Force invoke-interface on a class
    # method while keeping the original receiver and descriptor.
    bad = root / "wrong-dispatch.apk"
    with ZipFile(source) as apk, ZipFile(bad, "w") as invalid:
        dex = bytearray(apk.read("classes.dex"))
        path = root / "original.dex"
        path.write_bytes(dex)
        dump = run(TOOLS / ("dexdump" + EXE), "-d", path)
        line, = (s for s in dump.splitlines() if "BaseListFragmentPanel;.LJI:()" in s)
        offset = int(line.split(":", 1)[0], 16)
        assert dex[offset] == 0x6e
        dex[offset] = 0x72
        dex[12:32] = hashlib.sha1(dex[32:]).digest()
        struct.pack_into("<I", dex, 8, zlib.adler32(dex[12:]))
        invalid.writestr("classes.dex", dex)
        invalid.writestr("AndroidManifest.xml", apk.read("AndroidManifest.xml"))
    result = subprocess.run([CLI, "inspect", bad, "--patches", "speed"],
                            capture_output=True, text=True)
    assert result.returncode != 0 and "incompatible injected target" in result.stderr
    assert "BaseListFragmentPanel;->LJI()" in result.stderr


def verify(root, source):
    verify_invalid_dispatch(root, source)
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
    panel = "Lcom/ss/android/ugc/aweme/feed/panel/BaseListFragmentPanel;"
    assert f"{panel}.LIZLLL:" not in body
    getter = f"{panel}.LJI:()Lcom/ss/android/ugc/aweme/feed/model/Aweme;"
    assert body.count(getter) == 3
    for name in ("onFeedSpeedSelectedEvent", "onRenderFirstFrame"):
        first = body.split(f"BaseListFragmentPanel.{name}:", 1)[1].splitlines()[1]
        assert "invoke-virtual/range" in first and getter in first, first
    assert body.count("PlayerController;.applyRate:(F)V") == 2
    for method in ("country", "operator", "carrier", "sanitize", "feed", "follow", "wrap",
                   "init", "getSpeed", "speed", "watermark", "path", "restoreClear",
                   "clear", "redirect", "context"):
        assert f"Lrust/H;.{method}:" in body, method
    assert "loadLibrary" in dump("classes2.dex")

    # Exercise native ABI selection, compressed input libraries and stored media.
    with ZipFile(source, "a") as apk:
        for abi in ("arm64-v8a", "armeabi-v7a", "x86_64", "x86"):
            apk.writestr(f"lib/{abi}/libsample.so", b"sample" * 128, ZIP_DEFLATED)
        apk.writestr("assets/clip.mp4", b"video", ZIP_STORED)
        apk.writestr("assets/model/ttfacemodel/tt_face_v11.1.model", b"camera")
        apk.writestr("META-INF/androidx.sample.version", b"1.0")
        apk.writestr("META-INF/services/sample", b"keep")
        apk.writestr("DebugProbesKt.bin", b"debug")
    for abi, flags in (("arm64-v8a", []), ("armeabi-v7a", ["--abi", "armeabi-v7a"])):
        slim = root / f"{abi}.apk"
        run(CLI, "patch", source, slim, "--key", key, "--slim", *flags, *args)
        run(JAVA, "-jar", TOOLS / "lib/apksigner.jar", "verify", slim)
        with ZipFile(slim) as apk, slim.open("rb") as raw:
            assert apk.testzip() is None
            assert apk.read("META-INF/services/sample") == b"keep"
            assert "META-INF/androidx.sample.version" not in apk.namelist()
            assert "DebugProbesKt.bin" not in apk.namelist()
            assert "assets/model/ttfacemodel/tt_face_v11.1.model" not in apk.namelist()
            assert apk.getinfo("assets/clip.mp4").compress_type == ZIP_STORED
            assert apk.getinfo("classes2.dex").compress_type == ZIP_DEFLATED
            libs = {s for s in apk.namelist() if s.startswith("lib/")}
            assert libs == {f"lib/{abi}/libsample.so", f"lib/{abi}/libtiktok_core.so"}
            for name in libs | {"resources.arsc"}:
                info = apk.getinfo(name)
                raw.seek(info.header_offset + 26)
                start = info.header_offset + 30 + sum(struct.unpack("<HH", raw.read(4)))
                assert start % (16384 if name in libs else 4) == 0
                assert info.compress_type == ZIP_STORED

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
    print("Verified standard, slim and Manager APKs, v2 signing, resources, hooks and ARM alignment.")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        root = Path(temp)
        source = root / "sample.apk"
        build(root, source)
        verify(root, source)
