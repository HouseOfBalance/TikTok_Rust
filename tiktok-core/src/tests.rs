use super::*;

#[test]
fn config_parses_enabled_flags() {
    let cfg = Config::parse("feed=1\nshare=1\nspen=1\nui=1\n");
    assert!(cfg.feed && cfg.share && cfg.spen && cfg.ui && !cfg.download);
    let empty = Config::parse("");
    assert!(!empty.feed && !empty.share && !empty.download && !empty.spen && !empty.ui);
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
    use crate::spen::allow_auto_scroll;

    let mut a = SpenAction::Next;
    for expected in [
        SpenAction::Prev,
        SpenAction::Profile,
        SpenAction::Like,
        SpenAction::Pause,
        SpenAction::ToggleAutoScroll,
        SpenAction::ClearMode,
        SpenAction::Off,
        SpenAction::Next,
    ] {
        a = a.next_cycle();
        assert_eq!(a, expected);
        assert_eq!(SpenAction::from_u8(a.as_u8()), a);
        assert!(!a.label().is_empty());
    }
    // Preserve wire value 6 = Off for upgrades from older preferences.
    assert_eq!(SpenAction::from_u8(6), SpenAction::Off);
    assert_eq!(SpenAction::from_u8(7), SpenAction::ClearMode);

    // Auto-scroll guard blocks comments, non-home tabs, dialogs, keyboard input, and active swipes.
    assert!(allow_auto_scroll(true, true, false, false, true, false));
    assert!(!allow_auto_scroll(false, true, false, false, true, false));
    assert!(!allow_auto_scroll(true, false, false, false, true, false));
    assert!(!allow_auto_scroll(true, true, true, false, true, false));
    assert!(!allow_auto_scroll(true, true, false, true, true, false));
    assert!(!allow_auto_scroll(true, true, false, false, false, false));
    assert!(!allow_auto_scroll(true, true, false, false, true, true));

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

#[test]
fn settings_and_profile_tab_filters_drop_only_requested_items() {
    for hidden in [
        "my_wallet",
        "wallet",
        "analytics",
        "manage_posts",
        "commercial_content_library",
        "setting_ads",
        "join_amplify",
        "switch_inbox_mode",
        "tiktok_plus_benefits",
    ] {
        assert!(hooks::hide_settings_key(hidden), "should hide {hidden}");
    }
    for kept in [
        "order_center",
        "orders",
        "activity_center",
        "live",
        "account",
        "privacy",
        "display",
        "playback",
        "clear_cache",
    ] {
        assert!(!hooks::hide_settings_key(kept), "should keep {kept}");
    }
    // Keep ONLY Đã đăng (0), Tim (2), Lưu (6); strip Private (10), Showcase (12), Store (14), Repost (15), etc.
    for kept in [0, 2, 6] {
        assert!(
            hooks::keep_profile_tab_id(kept),
            "should keep tab id {kept}"
        );
    }
    for hidden in [3, 4, 10, 12, 14, 15, 16, 17, 18, 19, 20, 21, 22] {
        assert!(
            !hooks::keep_profile_tab_id(hidden),
            "should hide tab id {hidden}"
        );
    }
    for hidden in [
        "profile_tab_repost",
        "profile_tab_private",
        "profile_tab_ecommerce_showcase",
        "profile_tab_ecommerce_store",
        "profile_tab_music",
        "profile_tab_sticker_store",
    ] {
        assert!(
            !hooks::keep_profile_tab_name(hidden),
            "should hide {hidden}"
        );
    }
    for kept in [
        "profile_tab_public_post",
        "profile_tab_favorite",
        "profile_tab_like",
    ] {
        assert!(hooks::keep_profile_tab_name(kept), "should keep {kept}");
    }
}

#[test]
fn dock_aligns_cleanly_inside_stock_bottom_bar() {
    use crate::dock::{compute_dock_bounds, compute_dock_layout, compute_feed_shift, step_reveal};

    // Galaxy Note 10 Lite (1440x3200, density=3.6, gesture nav #osm at 2970..3146)
    let (h, margin) = compute_dock_bounds(3200, 2970, 176, 3.6);
    let top = 3200 - margin - h;
    let bottom = 3200 - margin;
    assert!(top >= 2975, "dock top {top} must clear seekbar at 2969");
    assert!(
        bottom <= 3146,
        "dock bottom {bottom} must stay above gesture inset"
    );

    // 3-button nav phone (1080x2400, density=3.0, #osm at 2110..2256)
    let (h3, margin3) = compute_dock_bounds(2400, 2110, 146, 3.0);
    let top3 = 2400 - margin3 - h3;
    let bottom3 = 2400 - margin3;
    assert!(top3 >= 2114, "dock top {top3} must clear seekbar at 2110");
    assert!(
        bottom3 <= 2256,
        "dock bottom {bottom3} must stay above 3-button nav"
    );

    // Collapsed dock lowers feed UI while preserving configurable lift_dp above bottom; expanded returns to 0
    let shift_low = compute_feed_shift(0.0, 176, 10, 3.6);
    let shift_closed = compute_feed_shift(0.0, 176, 17, 3.6);
    let shift_high = compute_feed_shift(0.0, 176, 24, 3.6);
    assert!(
        (105.0..=125.0).contains(&shift_closed),
        "closed shift {shift_closed} should leave ~17dp lift above bottom"
    );
    assert!(shift_low > shift_closed && shift_closed > shift_high);
    assert!(compute_feed_shift(1.0, 176, 17, 3.6).abs() < 0.01);

    // Shifted-left layout leaves a clean gap before the bottom-right corner toggle button
    for (sw, density) in [(1440, 3.6_f32), (1080, 3.0_f32)] {
        let (left, dock_w, toggle_w, right) = compute_dock_layout(sw, density);
        let dock_right = left + dock_w;
        let toggle_left = sw - right - toggle_w;
        assert!(
            dock_right < toggle_left,
            "dock right {dock_right} must clear toggle left {toggle_left}"
        );
    }

    // Reveal animation opens 0 -> 1 and closes 1 -> 0 smoothly
    let mut rev = 0.0_f32;
    let mut running = true;
    for _ in 0..40 {
        let (n, more) = step_reveal(rev, true, 0.016);
        rev = n;
        running = more;
        if !running {
            break;
        }
    }
    assert!(!running && (rev - 1.0).abs() < 0.001);
    for _ in 0..40 {
        let (n, more) = step_reveal(rev, false, 0.016);
        rev = n;
        running = more;
        if !running {
            break;
        }
    }
    assert!(!running && rev.abs() < 0.001);
}

#[test]
fn fullscreen_video_expands_portrait_without_cropping_landscape() {
    // Standard 9:16 portrait video on 20:9 screen fills 100% height proportionally
    assert_eq!(
        hooks::expand_portrait_video(1440, 2560, 1440, 3146),
        Some((1770, 3146))
    );
    // Tall 9:19.5 video fills 100% height
    assert_eq!(
        hooks::expand_portrait_video(1440, 3100, 1440, 3146),
        Some((1461, 3146))
    );
    // 16:9 landscape, 1:1 square, and 3:4 videos remain untouched
    assert_eq!(hooks::expand_portrait_video(1440, 810, 1440, 3146), None);
    assert_eq!(hooks::expand_portrait_video(1440, 1440, 1440, 3146), None);
    assert_eq!(hooks::expand_portrait_video(1440, 1920, 1440, 3146), None);
    // Already full-height video needs no change
    assert_eq!(hooks::expand_portrait_video(1770, 3146, 1440, 3146), None);
}

#[test]
fn liquid_glass_droplet_glides_stretches_and_drags_across_tabs() {
    use crate::dock::{match_stock_tab_slot, slot_for_x, DropletState};

    assert_eq!(match_stock_tab_slot("Trang chủ"), Some(0));
    assert_eq!(match_stock_tab_slot("Cửa hàng"), Some(1));
    assert_eq!(match_stock_tab_slot("Hộp thư"), Some(2));
    assert_eq!(match_stock_tab_slot("Hồ sơ"), Some(3));
    assert_eq!(match_stock_tab_slot("Shop"), Some(1));
    assert_eq!(match_stock_tab_slot("Inbox"), Some(2));
    assert_eq!(match_stock_tab_slot(""), None);

    // 4 equal slots inside 410px dock with 5px padding -> 100px per slot
    let (pos, idx) = slot_for_x(55.0, 410.0, 5.0);
    assert_eq!(idx, 0);
    assert!(pos.abs() < 0.01);
    let (pos, idx) = slot_for_x(355.0, 410.0, 5.0);
    assert_eq!(idx, 3);
    assert!((pos - 3.0).abs() < 0.01);

    // Tap on tab 2 -> glides smoothly with elastic stretch and settles at 2.0
    let mut d = DropletState::default();
    d.on_down(255.0, 410.0, 5.0);
    assert!(d.dragging && d.hovered == 2);
    assert_eq!(d.on_up(255.0, 410.0, 5.0, true), Some(2));
    assert!(!d.dragging && d.active == 2);
    let mut max_sx = 1.0_f32;
    let mut running = true;
    for _ in 0..120 {
        let (sx, sy, more) = d.step(0.016);
        max_sx = max_sx.max(sx);
        assert!((0.85..=1.01).contains(&sy));
        running = more;
        if !running {
            break;
        }
    }
    assert!(!running, "droplet should settle cleanly");
    assert!((d.x - 2.0).abs() < 0.01);
    assert!(max_sx > 1.08, "droplet should stretch mid-flight: {max_sx}");

    // Press-and-drag from tab 2 -> tab 3, then cancel -> recoils to tab 2
    d.on_down(255.0, 410.0, 5.0);
    assert!(d.on_move(355.0, 410.0, 5.0));
    assert_eq!(d.hovered, 3);
    let (sx, _, running) = d.step(0.016);
    assert!(running && sx > 1.05);
    assert_eq!(d.on_up(355.0, 410.0, 5.0, false), None);
    assert_eq!(d.active, 2);
    assert_eq!(d.target, 2.0);
}

#[test]
fn profile_clutter_matchers_hide_studio_and_expired_story_only() {
    use crate::dock::{is_expired_story_banner, is_profile_clutter_pill};

    assert!(is_profile_clutter_pill("TikTok Studio"));
    assert!(is_profile_clutter_pill("Creator tools"));
    assert!(is_profile_clutter_pill("Công cụ cho nhà sáng tạo"));
    assert!(!is_profile_clutter_pill("Đơn hàng của bạn"));
    assert!(!is_profile_clutter_pill("Your orders"));
    assert!(!is_profile_clutter_pill("TikTok Studio Đơn hàng của bạn"));

    assert!(is_expired_story_banner(
        "Xem Nhật ký đã hết hạn trong mục “Video riêng tư của bạn”"
    ));
    assert!(is_expired_story_banner(
        "View expired Stories in your Private videos"
    ));
    assert!(!is_expired_story_banner("Nhật ký đi biển cùng bạn bè"));
    assert!(!is_expired_story_banner(""));
}
