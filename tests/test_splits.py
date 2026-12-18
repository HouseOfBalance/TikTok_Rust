import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from select_splits import parse, select, Split


def fixture():
    return {name: Split(name, on_demand=True, owner=name.split(".config.")[0] if ".config." in name else "base")
            for name in ("base","df_a_dex","config.arm64_v8a","config.xxhdpi","config.vi",
                         "config.en","config.fr","config.xhdpi","config.armeabi_v7a",
                         "df_camera_biz","df_camera_biz.config.arm64_v8a","df_oppo_hyperboost",
                         "df_pipo_bnpl","df_live_cmaf","df_live_quic","df_live_rtmglobal",
                         "df_live_p2p","df_player_optional","df_im_bootfinish","df_search_biz",
                         "df_vmsdk","df_pitaya","df_player","df_unknown")}


class SplitTests(unittest.TestCase):
    def test_core_shop_and_unrecognized_modules_survive(self):
        kept = select(fixture(), "arm64-v8a", "xxhdpi", "vi,en")
        self.assertEqual(kept, {"base","df_a_dex","config.arm64_v8a","config.xxhdpi",
                                "config.vi","config.en","df_pipo_bnpl","df_live_cmaf",
                                "df_live_quic","df_live_rtmglobal","df_live_p2p",
                                "df_player_optional","df_im_bootfinish",
                                "df_search_biz","df_vmsdk","df_pitaya","df_player","df_unknown"})

    def test_dependency_closure_includes_module_configs(self):
        parts = fixture()
        parts["base"].deps.add("df_ship")
        parts["df_ship"] = Split("df_ship", on_demand=True, deps={"df_camera_biz"})
        self.assertIn("df_camera_biz.config.arm64_v8a", select(parts,"arm64-v8a","xxhdpi","en"))
        del parts["df_camera_biz"]
        with self.assertRaises(ValueError):
            select(parts,"arm64-v8a","xxhdpi","en")

    def test_delivery_element_beats_legacy_attribute(self):
        xml = '''  E: manifest (line=1)
    A: package="com.ss.android.ugc.trill"
    A: android:versionCode(0x0101021b)=(type 0x10)0x75304
    A: android:isFeatureSplit(0x0101055b)=(type 0x12)0xffffffff
    A: split="df_camera_biz"
    E: dist:module (line=3)
      A: dist:on-demand=(type 0x12)0xffffffff
      E: dist:delivery (line=4)
        E: dist:install-time (line=5)
    E: uses-split (line=6)
      A: android:name(0x01010003)="df_a_dex"'''
        parsed = parse(xml)
        self.assertFalse(parsed.on_demand)
        self.assertEqual(parsed.deps, {"df_a_dex"})
        self.assertTrue(parse(xml.replace("dist:install-time","dist:on-demand")).on_demand)
        parts = fixture()
        parts[parsed.name] = parsed
        self.assertIn(parsed.name, select(parts,"arm64-v8a","xxhdpi","vi"))

    def test_required_configs_fail_closed(self):
        for missing in ("base","df_a_dex","config.xxhdpi","config.arm64_v8a"):
            parts=fixture()
            del parts[missing]
            with self.assertRaises(ValueError):
                select(parts,"arm64-v8a","xxhdpi","vi")
        parts=fixture()
        parts["df_player"].requires.add("df_player__abi")
        with self.assertRaises(ValueError):
            select(parts,"arm64-v8a","xxhdpi","en")


if __name__ == "__main__":
    unittest.main()
