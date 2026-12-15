//! Host unit tests: `cargo test --lib --target aarch64-apple-darwin` (or the host's own target).

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use viper_rt::config::Config;

use crate::encode::{adler32, crc32_ieee, downscale_bgra, encode_bmp_24, encode_png_rgb};
use crate::feed::{
    ContactReaction, PostKind, ProfileId, ReactionQueue, SnapmaticFeed, SnapmaticPost, JASON_MODEL_HASH, LUCIA_MODEL_HASH,
    REACTION_DELAY_MAX_MS, REACTION_DELAY_MIN_MS,
};
use crate::gallery::render_gallery_html;
use crate::platform::{expand_env_vars, parent_dir, strip_viper_rt_dir, uniform, SystemTime};
use crate::screenshot::file_name;
use crate::settings::{key_label, migrate_and_seed, HOTKEYS, moved_binding, FrameMode, ImageFormat, Settings, DEFAULT_OUTPUT_DIR, KEY_CLEAN_FRAME, KEY_SCREENSHOT};

fn sample_feed() -> SnapmaticFeed {
    let mut feed = SnapmaticFeed::default();
    feed.add_post(SnapmaticPost {
        id: 1,
        profile: ProfileId::Jason,
        kind: PostKind::Photo,
        media_files: vec!["media/snap_1.bmp".to_string()],
        caption: "Golden hour in \"Vice Beach\" \\ sunset".to_string(),
        clock: "18:45".to_string(),
        x: 1420.5,
        y: -210.25,
        z: 12.0,
        heading: 95.5,
        likes: 42,
        reactions: vec![ContactReaction {
            contact: "Lucia".to_string(),
            emoji: "<3".to_string(),
        }],
    });
    feed.add_post(SnapmaticPost {
        id: 2,
        profile: ProfileId::Lucia,
        kind: PostKind::Reel,
        media_files: vec![
            "media/reel_2_00.bmp".to_string(),
            "media/reel_2_01.bmp".to_string(),
            "media/reel_2_02.bmp".to_string(),
        ],
        caption: "Trust? <script>alert(1)</script>".to_string(),
        clock: "22:10".to_string(),
        x: 100.0,
        y: 250.0,
        z: 30.0,
        heading: 180.0,
        likes: 88,
        reactions: vec![],
    });
    feed.add_post(SnapmaticPost {
        id: 3,
        profile: ProfileId::Jason,
        kind: PostKind::Reel,
        media_files: vec![],
        caption: "Late night cruise".to_string(),
        clock: "02:30".to_string(),
        x: -50.0,
        y: -1700.0,
        z: 5.0,
        heading: 45.0,
        likes: 64,
        reactions: vec![],
    });
    feed
}

fn read_u32_be(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// Unpacks a zlib stream made only of stored deflate blocks (what the PNG encoder writes).
fn inflate_stored(zlib: &[u8]) -> Vec<u8> {
    assert_eq!(zlib[0], 0x78);
    assert_eq!((zlib[0] as u16 * 256 + zlib[1] as u16) % 31, 0);
    let mut pos = 2usize;
    let mut raw = Vec::new();
    loop {
        let hdr = zlib[pos];
        assert_eq!((hdr >> 1) & 3, 0, "stored block expected");
        let len = u16::from_le_bytes([zlib[pos + 1], zlib[pos + 2]]);
        let nlen = u16::from_le_bytes([zlib[pos + 3], zlib[pos + 4]]);
        assert_eq!(len, !nlen);
        pos += 5;
        raw.extend_from_slice(&zlib[pos..pos + len as usize]);
        pos += len as usize;
        if hdr & 1 == 1 {
            break;
        }
    }
    assert_eq!(pos, zlib.len() - 4, "bytes left before the Adler-32");
    assert_eq!(read_u32_be(&zlib[pos..]), adler32(&raw));
    raw
}

#[test]
fn png_is_valid_and_lossless() {
    let bgra: Vec<u8> = vec![
        0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, // red, green, blue
        255, 255, 255, 255, 30, 20, 10, 255, 0, 0, 0, 255, // white, (10,20,30), black
    ];
    let png = encode_png_rgb(3, 2, &bgra).unwrap();
    assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    assert_eq!(read_u32_be(&png[8..12]), 13);
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!((read_u32_be(&png[16..20]), read_u32_be(&png[20..24])), (3, 2));
    assert_eq!(&png[24..29], &[8, 2, 0, 0, 0]);
    assert_eq!(read_u32_be(&png[29..33]), crc32_ieee(&png[12..29]));
    let idat_len = read_u32_be(&png[33..37]) as usize;
    assert_eq!(&png[37..41], b"IDAT");
    assert_eq!(read_u32_be(&png[41 + idat_len..45 + idat_len]), crc32_ieee(&png[37..41 + idat_len]));
    let raw = inflate_stored(&png[41..41 + idat_len]);
    assert_eq!(raw, vec![0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 255, 255, 255, 10, 20, 30, 0, 0, 0]);
    assert_eq!(&png[45 + idat_len..], &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
    assert_eq!(crc32_ieee(b"IEND"), 0xAE42_6082);
}

#[test]
fn png_spans_several_deflate_blocks() {
    // 200x120: 120 * (1 + 600) = 72,120 raw bytes, more than one 65,535-byte block.
    let (w, h) = (200u32, 120u32);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for i in 0..(w * h) as usize {
        bgra[i * 4] = i as u8;
        bgra[i * 4 + 1] = (i >> 3) as u8;
        bgra[i * 4 + 2] = (i >> 6) as u8;
        bgra[i * 4 + 3] = 255;
    }
    let png = encode_png_rgb(w, h, &bgra).unwrap();
    let idat_len = read_u32_be(&png[33..37]) as usize;
    let raw = inflate_stored(&png[41..41 + idat_len]);
    assert_eq!(raw.len(), h as usize * (1 + w as usize * 3));
    let last = (w * h - 1) as usize;
    assert_eq!(&raw[raw.len() - 3..], &[(last >> 6) as u8, (last >> 3) as u8, last as u8]);
}

#[test]
fn bmp_has_headers_and_padded_bottom_up_rows() {
    // 3x2: 9-byte rows padded to 12.
    let bgra: Vec<u8> = vec![
        0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, // top: red, green, blue
        255, 255, 255, 255, 0, 0, 0, 255, 0, 255, 255, 255, // bottom: white, black, yellow
    ];
    let bmp = encode_bmp_24(3, 2, &bgra).unwrap();
    assert_eq!(&bmp[0..2], b"BM");
    assert_eq!(bmp.len(), 78);
    assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 78);
    assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 54);
    assert_eq!(i32::from_le_bytes(bmp[18..22].try_into().unwrap()), 3);
    assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), 2);
    assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().unwrap()), 24);
    assert_eq!(&bmp[54..66], &[255, 255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 0]);
    assert_eq!(&bmp[66..78], &[0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0]);
    assert!(encode_bmp_24(0, 2, &bgra).is_none());
    assert!(encode_bmp_24(3, 2, &bgra[..10]).is_none());
}

#[test]
fn downscale_keeps_aspect_ratio() {
    let bgra = vec![0xAAu8; 16 * 8 * 4];
    let (w, h, out) = downscale_bgra(16, 8, &bgra, 8).unwrap();
    assert_eq!((w, h, out.len()), (8, 4, 8 * 4 * 4));
    assert_eq!(downscale_bgra(16, 8, &bgra, 0).unwrap().0, 16);
}

#[test]
fn feed_json_roundtrip() {
    let original = sample_feed();
    let parsed = SnapmaticFeed::from_json(&original.to_json()).unwrap();
    assert_eq!(parsed.next_id, original.next_id);
    assert_eq!(parsed.posts.len(), 3);
    assert_eq!(parsed.posts[0].caption, original.posts[0].caption);
    assert_eq!(parsed.posts[0].reactions[0].contact, "Lucia");
    assert_eq!(parsed.posts[1].kind, PostKind::Reel);
    assert_eq!(parsed.posts[1].media_files.len(), 3);
    assert_eq!(parsed.posts[1].profile, ProfileId::Lucia);
}

#[test]
fn protagonist_detection_and_profiles() {
    assert_eq!(ProfileId::from_model_hash(JASON_MODEL_HASH), ProfileId::Jason);
    assert_eq!(ProfileId::from_model_hash(LUCIA_MODEL_HASH), ProfileId::Lucia);
    assert_eq!(ProfileId::from_model_hash(0x1234_5678), ProfileId::LeonidaLocal);
    let feed = sample_feed();
    let jason: Vec<u64> = feed.posts_for_profile(ProfileId::Jason).iter().map(|p| p.id).collect();
    assert_eq!(jason, vec![3, 1]);
    let stats = feed.stats_for_profile(ProfileId::Jason);
    assert_eq!(
        (stats.photo_count, stats.reel_count, stats.total_likes, stats.total_reactions),
        (1, 1, 106, 1)
    );
}

#[test]
fn contact_reactions_are_delayed_and_deduplicated() {
    let mut feed = sample_feed();
    let mut queue = ReactionQueue::default();
    assert!(queue.schedule(&feed, 1, "Lucia", 10_000).is_none());
    let delay = queue.schedule(&feed, 2, "Jason", 10_000).unwrap();
    assert!((REACTION_DELAY_MIN_MS..=REACTION_DELAY_MAX_MS).contains(&delay));
    assert!(queue.schedule(&feed, 2, "Jason", 10_500).is_none());
    assert!(queue.process_due(&mut feed, 12_000).is_empty());
    let delivered = queue.process_due(&mut feed, 10_000 + delay);
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].toast_text(), "Jason reacted <3 to your Reel!");
    assert_eq!(feed.find_post(2).unwrap().likes, 89);
    assert!(queue.schedule(&feed, 2, "Jason", 20_000).is_none());
}

#[test]
fn gallery_html_lists_media_and_escapes() {
    let html = render_gallery_html(&sample_feed());
    assert!(html.contains("@jason_duval") && html.contains("@lucia_caminos"));
    assert!(html.contains("media/reel_2_00.bmp|media/reel_2_01.bmp|media/reel_2_02.bmp"));
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
}

#[test]
fn paths() {
    assert_eq!(strip_viper_rt_dir(r"D:\Games\GTA6\.viper-rt-abc123\"), r"D:\Games\GTA6");
    assert_eq!(strip_viper_rt_dir(r"D:\Games\GTA6\"), r"D:\Games\GTA6");
    assert_eq!(parent_dir(r"D:\Games\GTA6\.viper-rt-1\").as_deref(), Some(r"D:\Games\GTA6"));
    assert_eq!(parent_dir(r"D:\GTA6").as_deref(), Some(r"D:\"));
    let lookup = |name: &str| match name {
        "USERPROFILE" => Some(String::from(r"C:\Home\Player")),
        "LOCALAPPDATA" => Some(String::from(r"C:\Home\Player\AppData\Local")),
        _ => None,
    };
    assert_eq!(
        expand_env_vars(DEFAULT_OUTPUT_DIR, lookup),
        r"C:\Home\Player\Pictures\GTA_Screenshots"
    );
    assert_eq!(
        expand_env_vars("%LOCALAPPDATA%/GTA6/Shots/", lookup),
        r"C:\Home\Player\AppData\Local\GTA6\Shots"
    );
    assert_eq!(expand_env_vars("%UNKNOWN%\\Shots", lookup), r"%UNKNOWN%\Shots");
}

#[test]
fn screenshot_file_names() {
    let ts = SystemTime {
        year: 2026,
        month: 12,
        day_of_week: 2,
        day: 8,
        hour: 22,
        minute: 15,
        second: 4,
        milliseconds: 0,
    };
    assert_eq!(file_name("GTA6_", &ts, 1, "png"), "GTA6_20261208_221504_001.png");
    assert_eq!(
        file_name("Vice:City*Shots/", &ts, 42, "BMP"),
        "ViceCityShots20261208_221504_042.bmp"
    );
    assert_eq!(file_name("  <>:*?  ", &ts, 7, "png"), "GTA6_20261208_221504_007.png");
}

#[test]
fn fresh_config_gets_every_default() {
    let text = migrate_and_seed("", None, None).unwrap();
    let (cfg, problems) = Config::parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(Settings::from_config(&cfg), Settings::default());
    for (k, v) in [
        ("snap_photo", "X"),
        ("record_reel", "NumpadMultiply"),
        ("take_screenshot", "Pause"),
        ("clean_frame", "NumpadDecimal"),
    ] {
        assert_eq!(cfg.get(&format!("keys.{k}")), Some(v));
    }
    assert!(migrate_and_seed(&text, None, None).is_none(), "second run changes nothing");
}

#[test]
fn existing_snapmatic_config_keeps_its_keys() {
    let ours = "[keys]\nmenu = \"F7\"\nsnap_photo = \"Ctrl+K\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(ours, None, None).unwrap());
    assert_eq!(cfg.get("keys.menu"), Some("F7"));
    assert_eq!(cfg.get("keys.snap_photo"), Some("Ctrl+K"));
    assert_eq!(cfg.get("keys.record_reel"), Some("NumpadMultiply"));
    assert_eq!(cfg.get("mod.clean_frame"), Some("false"));
}

#[test]
fn screenshot_mod_settings_carry_over() {
    let ours = "[keys]\nmenu = \"F6\"\n";
    let shot = "[keys]\ntake_screenshot = \"Ctrl+F11\"\nmenu = \"F8\"\n\n[mod]\noutput_dir = \"D:\\\\Shots\"\nformat = \"bmp\"\nprefix = \"Pic_\"\nshutter_sound = false\ntoast_notifications = false\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(ours, Some(shot), None).unwrap());
    let s = Settings::from_config(&cfg);
    assert_eq!(s.output_dir, r"D:\Shots");
    assert_eq!(s.format, ImageFormat::Bmp);
    assert_eq!(s.prefix, "Pic_");
    assert!(!s.shutter_sound && !s.toast_notifications);
    assert!(s.screenshots && s.snapmatic && !s.clean_frame);
    assert_eq!(key_label(&cfg, &KEY_SCREENSHOT), "Ctrl+F11");
    assert_eq!(cfg.get("keys.menu"), Some("F6"), "our menu key stays");

    // An old `[settings]` section is read too.
    let legacy = "[settings]\nformat = \"bmp\"\nprefix = \"Old_\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed("", Some(legacy), None).unwrap());
    assert_eq!(cfg.get("mod.prefix"), Some("Old_"));
}

#[test]
fn our_values_win_over_the_old_mods() {
    let ours = "[mod]\nformat = \"png\"\n";
    let shot = "[mod]\nformat = \"bmp\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(ours, Some(shot), None).unwrap());
    assert_eq!(cfg.get("mod.format"), Some("png"));
}

#[test]
fn no_dof_vignette_settings_carry_over() {
    let frame = "[keys]\ntoggle = \"F10\"\n\n[mod]\ndisable_dof = true\ndisable_vignette = false\n";
    let (cfg, _) = Config::parse(&migrate_and_seed("", None, Some(frame)).unwrap());
    let s = Settings::from_config(&cfg);
    assert!(s.clean_frame);
    assert_eq!(s.frame_mode, FrameMode::DofOnly);
    assert_eq!(key_label(&cfg, &KEY_CLEAN_FRAME), "F10");

    // Both effects left on in the old mod: Clean frame starts off, removing both when turned on.
    let both_kept = "[mod]\ndisable_dof = false\ndisable_vignette = false\n";
    let (cfg, _) = Config::parse(&migrate_and_seed("", None, Some(both_kept)).unwrap());
    let s = Settings::from_config(&cfg);
    assert!(!s.clean_frame);
    assert_eq!(s.frame_mode, FrameMode::Both);
}

#[test]
fn new_hotkeys_avoid_keys_this_mod_already_uses() {
    // A menu key put on the defaults: they have no fallback, so they stay unbound.
    let ours = "[keys]\nmenu = \"Pause, NumpadDecimal\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(ours, None, None).unwrap());
    assert_eq!(cfg.get("keys.menu"), Some("Pause, NumpadDecimal"));
    assert_eq!(cfg.get("keys.take_screenshot"), Some("none"));
    assert_eq!(cfg.get("keys.clean_frame"), Some("none"));
    assert_eq!(cfg.get("keys.snap_photo"), Some("X"));

    // The old Screenshot Mod's key is not taken over when it collides either.
    let shot = "[keys]\ntake_screenshot = \"Pause\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(ours, Some(shot), None).unwrap());
    assert_eq!(cfg.get("keys.take_screenshot"), Some("none"));
}

#[test]
fn new_defaults_are_plain_keys() {
    for hk in HOTKEYS {
        for c in viper_rt::keys::parse_bindings(hk.default).unwrap() {
            assert!(!c.ctrl && !c.shift && !c.alt, "{} default {} is a chord", hk.action, hk.default);
        }
    }
}

#[test]
fn keys_left_on_the_old_defaults_move_once() {
    // What 0.2.0 seeded, plus a menu key the launcher assigned.
    let old = "[keys]\nmenu = \"F7\"\nsnap_photo = \"Alt+K\"\nrecord_reel = \"Alt+R\"\ntake_screenshot = \"F12\"\nclean_frame = \"F9\"\n";
    let text = migrate_and_seed(old, None, None).unwrap();
    let (cfg, _) = Config::parse(&text);
    assert_eq!(cfg.get("keys.snap_photo"), Some("X"));
    assert_eq!(cfg.get("keys.record_reel"), Some("NumpadMultiply"));
    assert_eq!(cfg.get("keys.take_screenshot"), Some("Pause"));
    assert_eq!(cfg.get("keys.clean_frame"), Some("NumpadDecimal"));
    assert_eq!(cfg.get("keys.menu"), Some("F7"));
    assert_eq!(cfg.get("mod.keys_version"), Some("4"));
    assert!(migrate_and_seed(&text, None, None).is_none(), "second run changes nothing");

    // What 0.2.1-0.2.3 wrote (keys_version 2), including the fallbacks they used when the default
    // was taken.
    for (shot, frame) in [("Ctrl+F12", "Ctrl+F9"), ("alt+f12", "Alt+F9"), ("Ctrl+Shift+F12", "Ctrl+Shift+F9")] {
        let v2 = alloc::format!(
            "[keys]\nsnap_photo = \"Alt+K\"\nrecord_reel = \"Alt+R\"\ntake_screenshot = \"{shot}\"\nclean_frame = \"{frame}\"\n\n[mod]\nkeys_version = \"2\"\n"
        );
        let (cfg, _) = Config::parse(&migrate_and_seed(&v2, None, None).unwrap());
        assert_eq!(cfg.get("keys.take_screenshot"), Some("Pause"), "{shot}");
        assert_eq!(cfg.get("keys.clean_frame"), Some("NumpadDecimal"), "{frame}");
        assert_eq!(cfg.get("keys.snap_photo"), Some("X"));
        assert_eq!(cfg.get("mod.keys_version"), Some("4"));
    }

    // What 0.2.4 wrote (keys_version 3): Snap Photo moves off NumpadDivide, the rest stays.
    let v3 = "[keys]\nsnap_photo = \"NumpadDivide\"\nrecord_reel = \"NumpadMultiply\"\ntake_screenshot = \"Pause\"\nclean_frame = \"Ctrl+F9\"\n\n[mod]\nkeys_version = \"3\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(v3, None, None).unwrap());
    assert_eq!(cfg.get("keys.snap_photo"), Some("X"));
    assert_eq!(cfg.get("keys.record_reel"), Some("NumpadMultiply"));
    assert_eq!(cfg.get("keys.clean_frame"), Some("Ctrl+F9"), "chosen after 0.2.4's move");
    assert_eq!(cfg.get("mod.keys_version"), Some("4"));

    // Keys the player changed stay.
    let custom = "[keys]\ntake_screenshot = \"F11\"\nclean_frame = \"none\"\nsnap_photo = \"Ctrl+K\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(custom, None, None).unwrap());
    assert_eq!(cfg.get("keys.take_screenshot"), Some("F11"));
    assert_eq!(cfg.get("keys.clean_frame"), Some("none"));
    assert_eq!(cfg.get("keys.snap_photo"), Some("Ctrl+K"));

    // Once moved by 0.2.1, choosing F12 again is the player's choice and is kept.
    let chosen = "[keys]\ntake_screenshot = \"F12\"\n\n[mod]\nkeys_version = \"2\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(chosen, None, None).unwrap());
    assert_eq!(cfg.get("keys.take_screenshot"), Some("F12"));
    // And after this move, choosing an old default again is kept too.
    let chosen = "[keys]\ntake_screenshot = \"Ctrl+F12\"\nsnap_photo = \"Alt+K\"\n\n[mod]\nkeys_version = \"4\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed(chosen, None, None).unwrap());
    assert_eq!(cfg.get("keys.take_screenshot"), Some("Ctrl+F12"));
    assert_eq!(cfg.get("keys.snap_photo"), Some("Alt+K"));

    // The merged mods' old default keys move too; their custom ones carry over.
    let shot = "[keys]\ntake_screenshot = \"F12\"\n";
    let frame = "[keys]\ntoggle = \"F9\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed("", Some(shot), Some(frame)).unwrap());
    assert_eq!(cfg.get("keys.take_screenshot"), Some("Pause"));
    assert_eq!(cfg.get("keys.clean_frame"), Some("NumpadDecimal"));
    let shot = "[keys]\ntake_screenshot = \"Insert\"\n";
    let (cfg, _) = Config::parse(&migrate_and_seed("", Some(shot), None).unwrap());
    assert_eq!(cfg.get("keys.take_screenshot"), Some("Insert"));
}

#[test]
fn settings_write_back_keeps_other_entries() {
    let (mut cfg, _) = Config::parse("[keys]\nmenu = \"F7\"\n\n[mod]\nextra = \"1\"\n");
    let mut s = Settings::default();
    s.clean_frame = true;
    s.frame_mode = FrameMode::VignetteOnly;
    s.write_into(&mut cfg);
    let (back, _) = Config::parse(&cfg.to_toml());
    assert_eq!(back.get("keys.menu"), Some("F7"));
    assert_eq!(back.get("mod.extra"), Some("1"));
    assert_eq!(Settings::from_config(&back), s);
    assert_eq!(back.get("mod.disable_dof"), Some("false"));
}

#[test]
fn a_0_2_0_config_gets_the_new_keys_in_the_same_start() {
    // Exactly what 0.2.0 wrote (its defaults seeded, the launcher's menu key), as the launcher
    // embedded it into this start before the mod ran.
    let embedded = "[keys]\nmenu = \"F8\"\nsnap_photo = \"Alt+K\"\nrecord_reel = \"Alt+R\"\ntake_screenshot = \"F12\"\nclean_frame = \"F9\"\n\n[mod]\nsnapmatic = true\nscreenshots = true\nclean_frame = false\n";
    let (was, _) = Config::parse(embedded);
    let (now, _) = Config::parse(&migrate_and_seed(embedded, None, None).unwrap());
    let moved = |action: &str| {
        let key = alloc::format!("keys.{action}");
        moved_binding(was.get(&key), now.get(&key))
    };
    let plain = |k: viper_rt::keys::Key| vec![viper_rt::keys::Chord::new(k)];
    assert_eq!(moved("take_screenshot"), Some(plain(viper_rt::keys::Key::Pause)));
    assert_eq!(moved("clean_frame"), Some(plain(viper_rt::keys::Key::NumpadDecimal)));
    assert_eq!(moved("snap_photo"), Some(plain(viper_rt::keys::Key::X)));
    assert_eq!(moved("record_reel"), Some(plain(viper_rt::keys::Key::NumpadMultiply)));
    assert_eq!(moved("menu"), None, "the menu key stays");

    // The next start embeds the migrated file: nothing moves any more.
    let (again, _) = Config::parse(&now.to_toml());
    assert_eq!(moved_binding(again.get("keys.take_screenshot"), now.get("keys.take_screenshot")), None);

    // A key the player chose is not moved, and neither is a fresh install's missing key.
    let custom = "[keys]\ntake_screenshot = \"F11\"\n";
    let (was, _) = Config::parse(custom);
    let (now, _) = Config::parse(&migrate_and_seed(custom, None, None).unwrap());
    assert_eq!(moved_binding(was.get("keys.take_screenshot"), now.get("keys.take_screenshot")), None);
    assert_eq!(moved_binding(None, Some("Pause")), None);
}

#[test]
fn flat_captures_count_as_blank() {
    // A pure white frame (what GDI returns for a flip-model window) is blank, alpha ignored.
    let white = vec![255u8; 4 * 64];
    assert!(uniform(&white));
    let mut alpha_only = white.clone();
    alpha_only[7] = 0;
    assert!(uniform(&alpha_only));
    let mut real = white;
    real[40] = 12;
    assert!(!uniform(&real));
    assert!(uniform(&[]));
}

#[test]
fn drone_inertia_damping_roll_and_fov_are_stable() {
    use crate::cinematic::{
        CinematicSettings, DroneRig, FlightInput, FlightMode, MAX_FOV, MAX_ROLL_RAD, MIN_FOV,
    };
    use viper::{Rotation, Vec3};

    let mut cfg = CinematicSettings::default();
    cfg.flight_mode = FlightMode::Drone;
    cfg.speed_mult = 1.0;
    cfg.accel = 8.0;
    cfg.linear_damping = 4.5;
    cfg.angular_damping = 7.5;

    let mut rig = DroneRig::default();
    let thrust = FlightInput {
        forward: 1.0,
        right: 0.25,
        up: 0.5,
        yaw: 0.5,
        pitch: 0.2,
        roll: 1.0,
        zoom: -1.0,
        turbo: false,
        crawl: false,
    };
    // Accelerate smoothly over 1 second (60 ticks)
    for _ in 0..60 {
        rig.step(&thrust, &cfg, 1.0 / 60.0);
    }
    let peak_speed = rig.velocity.length();
    assert!(peak_speed > 8.0 && peak_speed <= 14.5, "peak speed={peak_speed}");
    assert!(rig.rotation.roll > 0.3 && rig.rotation.roll <= MAX_ROLL_RAD);
    assert!(rig.fov < 45.0 && rig.fov >= MIN_FOV);

    // Release input -> momentum glides smoothly and damps back to rest with zero blowup
    let zero = FlightInput::default();
    let pos_at_release = rig.position;
    rig.step(&zero, &cfg, 1.0 / 60.0);
    assert!(rig.position.distance(pos_at_release) > 0.05, "drone must glide with momentum");
    for _ in 0..180 {
        rig.step(&zero, &cfg, 1.0 / 60.0);
    }
    assert!(rig.velocity.length() < 0.05, "drone should damp cleanly to rest");

    // Turbo & Crawl modifiers + Direct mode instantaneous response
    cfg.flight_mode = FlightMode::Direct;
    let mut direct = DroneRig::default();
    let turbo_in = FlightInput {
        forward: 1.0,
        turbo: true,
        zoom: 10.0,
        ..Default::default()
    };
    direct.step(&turbo_in, &cfg, 0.1);
    assert!(direct.velocity.length() > 35.0, "turbo speed expected ~42 m/s");
    assert!(direct.fov <= MAX_FOV);

    // Extreme roll clamping stays within ±90°
    let mut r_clamp = DroneRig::default();
    r_clamp.rotation = Rotation { pitch: 0.0, roll: MAX_ROLL_RAD, yaw: 0.0 };
    r_clamp.step(&FlightInput { roll: 1.0, ..Default::default() }, &cfg, 0.1);
    assert!((r_clamp.rotation.roll - MAX_ROLL_RAD).abs() < 1e-4);
    assert!(r_clamp.position.is_finite() && Vec3::new(0.0, 0.0, 0.0).is_finite());
}

#[test]
fn catmull_rom_spline_dolly_interpolates_pos_roll_fov_and_yaw_seam() {
    use crate::cinematic::{DollyEasing, DollyTrack, Keyframe, MAX_KEYFRAMES};
    use viper::{Rotation, Vec3};

    let mut track = DollyTrack::new("Vice Beach Flyover");
    // Cross the ±pi yaw seam cleanly (3.0 rad -> -3.0 rad should travel ~0.283 rad, NOT 6.0 rad!)
    assert!(track.push(Keyframe {
        position: Vec3::new(0.0, 0.0, 10.0),
        rotation: Rotation { pitch: -0.1, roll: -0.2, yaw: 3.0 },
        fov: 60.0,
        duration_secs: 2.0,
    }));
    assert!(track.push(Keyframe {
        position: Vec3::new(20.0, 10.0, 15.0),
        rotation: Rotation { pitch: 0.0, roll: 0.2, yaw: -3.0 },
        fov: 40.0,
        duration_secs: 2.0,
    }));
    assert!(track.push(Keyframe {
        position: Vec3::new(40.0, 0.0, 20.0),
        rotation: Rotation { pitch: 0.1, roll: 0.0, yaw: -2.6 },
        fov: 50.0,
        duration_secs: 2.0,
    }));

    assert!((track.total_duration(false) - 4.0).abs() < 1e-4);
    assert!((track.total_duration(true) - 6.0).abs() < 1e-4);

    // Midpoint of segment 0 (t=1.0s): position smoothly mid-way, roll ~0, FOV ~50, yaw near ±pi!
    let (mid, done) = track.evaluate(1.0, DollyEasing::Smoothstep, false).unwrap();
    assert!(!done);
    assert!(mid.position.x > 8.0 && mid.position.x < 12.0, "mid.x={}", mid.position.x);
    assert!(mid.rotation.roll.abs() < 0.05, "mid.roll={}", mid.rotation.roll);
    assert!(mid.fov > 46.0 && mid.fov < 54.0, "mid.fov={}", mid.fov);
    assert!(
        mid.rotation.yaw.abs() > 2.9,
        "yaw must cross shortest arc over ±pi seam, got {}",
        mid.rotation.yaw
    );

    // End of non-looped track hits final keyframe & signals finished=true
    let (end, done_end) = track.evaluate(4.5, DollyEasing::EaseInOut, false).unwrap();
    assert!(done_end);
    assert!((end.position.x - 40.0).abs() < 1e-3);
    assert!((end.fov - 50.0).abs() < 1e-3);

    // Looped track never finishes and wraps cleanly past total_duration
    let (wrapped, done_loop) = track.evaluate(7.0, DollyEasing::Linear, true).unwrap();
    assert!(!done_loop);
    assert!(wrapped.position.is_finite());

    // Cap at MAX_KEYFRAMES (12)
    while track.keyframes.len() < MAX_KEYFRAMES {
        assert!(track.push(track.keyframes[0]));
    }
    assert!(!track.push(track.keyframes[0]));
}

#[test]
fn entity_follow_tracks_moving_target_with_orbit_offset_and_velocity_lead() {
    use crate::cinematic::{step_entity_follow, DroneRig, FollowConfig, FollowStyle};
    use viper::{Rotation, Vec3};

    let mut rig = DroneRig::default();
    rig.rotation = Rotation { pitch: 0.0, roll: 0.15, yaw: 0.0 };
    let fcfg = FollowConfig {
        style: FollowStyle::OrbitLookAt,
        orbit_distance: 8.0,
        orbit_height: 2.5,
        orbit_side: 2.0,
        look_lead: 3.0,
        smooth_rate: 8.0,
    };

    // Moving car heading north (+Y at heading=0) at 20 m/s
    let mut car_pos = Vec3::new(100.0, 200.0, 10.0);
    let car_vel = Vec3::new(0.0, 20.0, 0.0);
    for _ in 0..90 {
        car_pos.y += car_vel.y * (1.0 / 60.0);
        step_entity_follow(&mut rig, car_pos, 0.0, car_vel, &fcfg, 1.0 / 60.0);
    }

    // Camera should sit behind & slightly right & above the moving car, keeping Dutch roll intact!
    assert!(rig.position.z > car_pos.z + 1.5, "cam should be above car");
    assert!(rig.position.y < car_pos.y - 4.0, "cam should trail behind car");
    assert!(rig.position.x > car_pos.x + 1.0, "cam should hold side offset");
    assert!((rig.rotation.roll - 0.15).abs() < 1e-4, "Dutch roll preserved during follow");
}

#[test]
fn dolly_track_and_cinematic_settings_roundtrip() {
    use crate::cinematic::{
        handheld_shake_offset, DollyEasing, DollyTrack, FlightMode, Keyframe, ShakePreset,
    };
    use viper::{Rotation, Vec3};

    let mut track = DollyTrack::new("Track 1");
    track.push(Keyframe {
        position: Vec3::new(123.45, -678.9, 14.25),
        rotation: Rotation { pitch: -0.15, roll: 0.25, yaw: 1.57 },
        fov: 42.5,
        duration_secs: 4.5,
    });
    track.push(Keyframe {
        position: Vec3::new(160.0, -640.0, 22.0),
        rotation: Rotation { pitch: 0.05, roll: -0.1, yaw: 2.1 },
        fov: 65.0,
        duration_secs: 3.0,
    });
    let raw = track.serialize();
    let parsed = DollyTrack::deserialize(&raw).expect("track must deserialize");
    assert_eq!(parsed.name, "Track 1");
    assert_eq!(parsed.keyframes.len(), 2);
    assert!((parsed.keyframes[0].position.x - 123.45).abs() < 0.01);
    assert!((parsed.keyframes[0].rotation.roll - 0.25).abs() < 0.001);
    assert!((parsed.keyframes[1].fov - 65.0).abs() < 0.1);

    // Handheld shake bounds
    let (sp0, sr0) = handheld_shake_offset(ShakePreset::Off, 5.0);
    assert_eq!(sp0.length(), 0.0);
    assert_eq!(sr0.pitch, 0.0);
    let (sp_act, sr_act) = handheld_shake_offset(ShakePreset::Action, 3.25);
    assert!(sp_act.length() > 0.0 && sp_act.length() < 0.5);
    assert!(sr_act.roll.abs() < 0.1);

    // Settings write/read roundtrip preserves all new cinematic fields cleanly
    let mut s = Settings::default();
    s.cinematic.flight_mode = FlightMode::Direct;
    s.cinematic.speed_mult = 2.5;
    s.cinematic.shake = ShakePreset::Documentary;
    s.cinematic.dolly_easing = DollyEasing::EaseInOut;
    s.cinematic.dolly_loop = true;
    s.cinematic.dolly_hide_hud = false;
    let mut cfg = Config::default();
    s.write_into(&mut cfg);
    let back = Settings::from_config(&cfg);
    assert_eq!(back.cinematic.flight_mode, FlightMode::Direct);
    assert!((back.cinematic.speed_mult - 2.5).abs() < 0.01);
    assert_eq!(back.cinematic.shake, ShakePreset::Documentary);
    assert_eq!(back.cinematic.dolly_easing, DollyEasing::EaseInOut);
    assert!(back.cinematic.dolly_loop);
    assert!(!back.cinematic.dolly_hide_hud);
}
