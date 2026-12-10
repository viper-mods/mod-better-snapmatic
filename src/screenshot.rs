//! Screenshots: the game window at full resolution, saved as PNG or BMP with a timestamped name
//! (`GTA6_20261208_221500_001.png`) in the folder the player picked.

use alloc::format;
use alloc::string::String;

use viper::Game;

use crate::encode::{encode_bmp_24, encode_png_rgb};
use crate::platform::{capture_window_bgra, ensure_dir_all, expand_path, join_path, local_time, path_exists, write_bytes, SystemTime};
use crate::play_sound;
use crate::settings::{sanitize_prefix, ImageFormat, Settings, DEFAULT_OUTPUT_DIR};

/// What the menu shows about this session's screenshots.
#[derive(Default)]
pub struct Session {
    pub count: u32,
    pub last_name: Option<String>,
    pub last_size: Option<(u32, u32)>,
}

/// The destination folder with `%VAR%`s expanded.
pub fn output_dir(s: &Settings) -> String {
    let raw = if s.output_dir.trim().is_empty() {
        DEFAULT_OUTPUT_DIR
    } else {
        s.output_dir.as_str()
    };
    expand_path(raw)
}

/// `<prefix>YYYYMMDD_HHMMSS_NNN.<ext>`.
pub fn file_name(prefix: &str, ts: &SystemTime, seq: u32, ext: &str) -> String {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    format!(
        "{}{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}.{}",
        sanitize_prefix(prefix),
        ts.year,
        ts.month.min(99),
        ts.day.min(99),
        ts.hour.min(99),
        ts.minute.min(99),
        ts.second.min(99),
        seq.min(999),
        if ext.is_empty() { "png" } else { ext.as_str() }
    )
}

fn fail(g: &Game<'_>, s: &Settings, why: &str) {
    viper::log!("photo-screenshot: screenshot failed: {why}");
    if s.shutter_sound {
        play_sound(g, false);
    }
    if s.toast_notifications {
        let _ = g.notify(&format!("Screenshot failed: {why}."));
    }
}

/// Captures and saves one screenshot.
pub fn take(g: &Game<'_>, s: &Settings, session: &mut Session) {
    let dir = output_dir(s);
    if !ensure_dir_all(&dir) {
        return fail(g, s, "could not create the destination folder");
    }
    let Some((w, h, bgra)) = capture_window_bgra() else {
        return fail(g, s, "the game window can't be captured (minimized or exclusive fullscreen)");
    };
    let bytes = match s.format {
        ImageFormat::Png => encode_png_rgb(w, h, &bgra),
        ImageFormat::Bmp => encode_bmp_24(w, h, &bgra),
    };
    let Some(bytes) = bytes else {
        return fail(g, s, "image encoding error");
    };
    let ts = local_time();
    let ext = s.format.as_str();
    let Some((name, path)) = (1..=999u32)
        .map(|seq| {
            let name = file_name(&s.prefix, &ts, seq, ext);
            let path = join_path(&dir, &name);
            (name, path)
        })
        .find(|(_, path)| !path_exists(path))
    else {
        return fail(g, s, "too many screenshots this second");
    };
    if !write_bytes(&path, &bytes) {
        return fail(g, s, "could not write the file");
    }
    session.count = session.count.saturating_add(1);
    session.last_name = Some(name.clone());
    session.last_size = Some((w, h));
    viper::log!("photo-screenshot: saved {path} ({w}x{h}, {} bytes)", bytes.len());
    if s.shutter_sound {
        play_sound(g, true);
    }
    if s.toast_notifications {
        let _ = g.notify(&format!("Screenshot saved: {name} ({w}x{h})"));
    }
}
