use super::*;

#[test]
fn config_parses_enabled_flags() {
    let cfg = Config::parse("feed=1\nshare=1\nspen=1\n");
    assert!(cfg.feed && cfg.share && cfg.spen && !cfg.download);
    let empty = Config::parse("");
    assert!(!empty.feed && !empty.share && !empty.download && !empty.spen);
}

#[test]
fn spen_button_machine_handles_single_double_and_hold() {
    use crate::spen::{is_handled_key, map_key, swipe_points, ButtonMachine, Gesture};

    // Single click -> waits debounce -> Single
    let mut m = ButtonMachine::default();
    assert_eq!(m.on_button(true, 100), (None, Some(450)));
    assert_eq!(m.on_button(false, 200), (None, Some(280)));
    assert_eq!(m.on_tick(400), None);
    assert_eq!(m.on_tick(480), Some(Gesture::Single));
    assert_eq!(m.on_tick(600), None);

    // Double click within 280ms -> Double immediately
    assert_eq!(m.on_button(true, 1000), (None, Some(450)));
    assert_eq!(m.on_button(false, 1080), (None, Some(280)));
    assert_eq!(m.on_button(true, 1180), (None, Some(450)));
    assert_eq!(m.on_button(false, 1250), (Some(Gesture::Double), None));
    assert_eq!(m.on_tick(2000), None);

    // Hold >= 450ms -> Hold on timer, release does not double-fire
    assert_eq!(m.on_button(true, 3000), (None, Some(450)));
    assert_eq!(m.on_tick(3449), None);
    assert_eq!(m.on_tick(3450), Some(Gesture::Hold));
    assert_eq!(m.on_button(false, 3600), (None, None));

    // Remote Bluetooth S Pen key mapping
    assert!(is_handled_key(93) && is_handled_key(92) && is_handled_key(140));
    assert!(!is_handled_key(4)); // Back key must never be intercepted
    assert_eq!(map_key(93, 0, false), Some(Gesture::Single));
    assert_eq!(map_key(92, 0, false), Some(Gesture::Double));
    assert_eq!(map_key(140, 0, false), Some(Gesture::Hold));
    assert_eq!(map_key(93, 1, false), Some(Gesture::Hold));
    assert_eq!(map_key(93, 0, true), Some(Gesture::Hold));
    assert_eq!(map_key(85, 0, false), Some(Gesture::Single));
    assert_eq!(map_key(87, 0, false), Some(Gesture::Double));
    assert_eq!(map_key(88, 0, false), Some(Gesture::Hold));

    // Swipe geometry stays inside safe viewport bounds
    let (x0, y0, x1, y1) = swipe_points(SpenAction::Next, 1080.0, 2400.0);
    assert!(x0 == x1 && y0 > y1);
    let (_, py0, _, py1) = swipe_points(SpenAction::Prev, 1080.0, 2400.0);
    assert!(py0 < py1);
    let (px0, _, px1, _) = swipe_points(SpenAction::Profile, 1080.0, 2400.0);
    assert!(px0 > px1);
}

#[test]
fn spen_actions_and_speeds_cycle_cleanly() {
    let mut a = SpenAction::Next;
    for expected in [
        SpenAction::Prev,
        SpenAction::Profile,
        SpenAction::Like,
        SpenAction::Pause,
        SpenAction::ToggleAutoScroll,
        SpenAction::Off,
        SpenAction::Next,
    ] {
        a = a.next_cycle();
        assert_eq!(a, expected);
        assert_eq!(SpenAction::from_u8(a.as_u8()), a);
        assert!(!a.label().is_empty());
    }
    assert_eq!(next_speed(1.0), 1.25);
    assert_eq!(next_speed(1.25), 1.5);
    assert_eq!(next_speed(1.5), 2.0);
    assert_eq!(next_speed(2.0), 1.0);
    assert_eq!(speed_label(1.25), "1.25x");
    assert_eq!(speed_label(1.5), "1.5x");
    assert_eq!(speed_label(2.0), "2.0x");
    assert_eq!(speed_label(1.0), "1.0x");
}

#[test]
fn disabled_filters_keep_videos_and_skip_expensive_lookups() {
    let f = Filters::default();
    assert!(!f.any_active());
    assert!(!f.rejects(
        |_| panic!(),
        || panic!(),
        || panic!(),
        || panic!(),
        || panic!()
    ));
}

#[test]
fn feed_applies_related_flags_duration_keywords_and_keeps_missing_statistics() {
    let f = Filters {
        ads: true,
        live: true,
        image: true,
        story: true,
        shop: true,
        views: Some((2, 5)),
        likes: Some((1, 8)),
        duration: Some((5, 180)),
        keywords: parse_keywords(" #Ad , Review, , "),
    };
    assert!(f.any_active());
    assert_eq!(f.keywords, vec!["#ad", "review"]);
    for flag in [
        c"isAd",
        c"isWithPromotionalMusic",
        c"isLive",
        c"isLiveReplay",
        c"isImage",
        c"isPhotoMode",
        c"getIsTikTokStory",
    ] {
        assert!(f.rejects(
            |name| name == flag,
            || panic!(),
            || panic!(),
            || panic!(),
            || panic!()
        ));
    }
    assert!(f.rejects(
        |_| false,
        || None,
        || Some("https://x?placeholder_product_id=1".into()),
        || None,
        || None,
    ));
    assert!(!f.rejects(|_| false, || None, || None, || None, || None));
    assert!(f.rejects(|_| false, || None, || None, || Some(3), || None));
    assert!(!f.rejects(|_| false, || None, || None, || Some(60), || None));
    assert!(f.rejects(|_| false, || None, || None, || Some(200), || None));
    assert!(f.rejects(
        |_| false,
        || None,
        || None,
        || Some(30),
        || Some("Best REVIEW ever #viral".into()),
    ));
    assert!(!f.rejects(
        |_| false,
        || None,
        || None,
        || Some(30),
        || Some("Funny cat clip".into()),
    ));
    for (counts, reject) in [
        ((1, 2), true),
        ((2, 1), false),
        ((5, 9), true),
        ((6, 1), true),
    ] {
        assert_eq!(
            f.rejects(|_| false, || Some(counts), || None, || None, || None),
            reject
        );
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
    let (lo, hi) = parse_range("3-6").unwrap();
    assert_eq!((lo, hi), (3, 6));
    assert_eq!(parse_range("0-9223372036854775807"), Some((0, i64::MAX)));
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
fn rewrites_gms_actions_for_revanced() {
    assert_eq!(
        hooks::rewrite_gms_action("com.google.android.gms.auth.GOOGLE_SIGN_IN").as_deref(),
        Some("app.revanced.android.gms.auth.GOOGLE_SIGN_IN")
    );
    assert_eq!(
        hooks::rewrite_gms_action("app.revanced.android.gms.auth.GOOGLE_SIGN_IN"),
        None
    );
    assert_eq!(
        hooks::rewrite_gms_action("android.intent.action.VIEW"),
        None
    );
}
