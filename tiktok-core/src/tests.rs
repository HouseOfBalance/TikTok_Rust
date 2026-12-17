use super::*;

#[test]
fn sim_is_opt_in_and_respects_saved_overrides() {
    let cfg = Config::parse("country=us\noperator=310160\ncarrier=T-Mobile");
    assert_eq!(
        cfg.sim_settings(true, |_| None).unwrap(),
        ["us", "310160", "T-Mobile"]
    );
    assert_eq!(
        cfg.sim_settings(true, |key| Some(
            match key {
                "simspoof_iso" => "vn",
                "simspoof_mccmnc" => "45204",
                "simspoof_op_name" => "Viettel",
                _ => panic!(),
            }
            .into()
        ))
        .unwrap(),
        ["vn", "45204", "Viettel"]
    );
    assert_eq!(
        cfg.sim_settings(true, |_| Some("!".into())).unwrap(),
        ["us", "310160", "T-Mobile"]
    );
    assert!(cfg.sim_settings(false, |_| panic!()).is_none());
    assert!(Config::default().sim_settings(true, |_| panic!()).is_none());
}

#[test]
fn sim_inputs_follow_the_cli_format() {
    for (key, good, bad) in [
        ("simspoof_iso", "us", "US"),
        ("simspoof_iso", "vn", "v1"),
        ("simspoof_mccmnc", "00101", "0010"),
        ("simspoof_mccmnc", "123456", "1234567"),
        ("simspoof_mccmnc", "123456", "12345a"),
        ("simspoof_op_name", "A_. 1-A", "!"),
        ("simspoof_op_name", "Tel", ""),
        (
            "simspoof_op_name",
            "01234567890123456789012345678901",
            "012345678901234567890123456789012",
        ),
    ] {
        assert!(valid_sim(key, good));
        assert!(!valid_sim(key, bad));
    }
}

#[test]
fn disabled_filters_keep_videos_and_skip_expensive_lookups() {
    assert!(!Filters::default().rejects(|_| panic!(), || panic!(), || panic!()));
}

#[test]
fn feed_applies_related_flags_and_keeps_missing_statistics() {
    let f = Filters {
        ads: true,
        live: true,
        image: true,
        story: true,
        shop: true,
        views: Some(2..=5),
        likes: Some(1..=8),
    };
    for flag in [
        c"isAd",
        c"isWithPromotionalMusic",
        c"isLive",
        c"isLiveReplay",
        c"isImage",
        c"isPhotoMode",
        c"getIsTikTokStory",
    ] {
        assert!(f.rejects(|name| name == flag, || panic!(), || panic!()));
    }
    assert!(f.rejects(
        |_| false,
        || None,
        || Some("https://x?placeholder_product_id=1".into())
    ));
    assert!(!f.rejects(|_| false, || None, || None));
    for (counts, reject) in [
        ((1, 2), true),
        ((2, 1), false),
        ((5, 9), true),
        ((6, 1), true),
    ] {
        assert_eq!(f.rejects(|_| false, || Some(counts), || None), reject);
    }
}

#[test]
fn removes_queries_only_from_web_links() {
    let text = "✓ https://a/?u=1&b=2#x http://b?q=3<keep> ftp://d?x";
    assert_eq!(sanitize(text), "✓ https://a/#x http://b<keep> ftp://d?x");
    for same in ["https://a/#x?z", "https://x", "what?", ""] {
        assert_eq!(sanitize(same), same);
    }
}

#[test]
fn counts_are_inclusive_and_fit_android_long() {
    let range = parse_range("3-6").unwrap();
    assert!(range.contains(&3) && range.contains(&6));
    assert!(!range.contains(&2) && !range.contains(&7));
    assert_eq!(parse_range("0-9223372036854775807"), Some(0..=i64::MAX));
    for bad in ["", "-1-3", "3-1", "1-2-3", "0-9223372036854775808"] {
        assert_eq!(parse_range(bad), None);
    }
}

#[test]
fn paths_are_relative_to_public_media_directories() {
    for good in ["DCIM/TikTok", "Movies/Một/Two", "Pictures/Photo edits"] {
        assert!(valid_path(good));
    }
    for bad in [
        "",
        "Movies",
        "/DCIM/P",
        "DCIM/",
        "Downloads/q",
        "Pictures/../x",
        "Movies/x\\y",
        "Movies/x/./a",
        "Movies/a\n",
    ] {
        assert!(!valid_path(bad));
    }
}

#[test]
fn sim_requires_all_three_patch_options() {
    let cfg = Config::parse("feed=1\nshare=1\ncountry=us\noperator=310160\ncarrier=T-Mobile\n");
    assert!(cfg.feed && cfg.share && !cfg.download);
    assert_eq!(cfg.sim.unwrap(), ["us", "310160", "T-Mobile"]);
    assert!(Config::parse("country=us\noperator=310160").sim.is_none());
    assert!(Config::parse("country=xx\noperator=12x\ncarrier=Foo")
        .sim
        .is_none());
    assert!(Config::parse("").sim.is_none());
}
