//! The mod's settings, all in `mods\viper_better_snapmatic.toml` (the file the launcher's setup
//! page and Key Bindings tab edit), and the one-time carry-over from the mods merged into this one.
//!
//! ```toml
//! [keys]
//! snap_photo = "X"
//! record_reel = "NumpadMultiply"
//! take_screenshot = "Pause"
//! clean_frame = "NumpadDecimal"
//!
//! [mod]
//! snapmatic = true              # each part can be switched off on its own
//! screenshots = true
//! clean_frame = false
//! output_dir = "%USERPROFILE%\\Pictures\\GTA_Screenshots"
//! format = "png"                # or "bmp"
//! prefix = "GTA6_"
//! shutter_sound = true
//! toast_notifications = true
//! disable_dof = true            # what Clean frame removes
//! disable_vignette = true
//! ```
//!
//! Snapmatic's own options (auto-send, Reel length, caption style, gallery) stay in the mod's
//! store (`mods\viper-better-snapmatic\store.txt`), where they always were.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use viper_rt::config::{self, Config};
use viper_rt::keys::{parse_bindings, Chord};

use crate::cinematic::{CinematicSettings, DollyEasing, FlightMode, ShakePreset};

/// This mod's config file, relative to the game folder.
pub const TOML_REL: &str = "mods\\viper_better_snapmatic.toml";
/// This mod's DLL, relative to the game folder.
pub const DLL_REL: &str = "mods\\viper_better_snapmatic.dll";
/// The merged Screenshot Mod's config and DLL.
pub const LEGACY_SHOT_TOML: &str = "mods\\viper_screenshot_mod.toml";
pub const LEGACY_SHOT_DLL: &str = "mods\\viper_screenshot_mod.dll";
/// The merged No DoF & Vignette mod's config and DLL.
pub const LEGACY_FRAME_TOML: &str = "mods\\viper_no_dof_vignette.toml";
pub const LEGACY_FRAME_DLL: &str = "mods\\viper_no_dof_vignette.dll";

pub const DEFAULT_OUTPUT_DIR: &str = "%USERPROFILE%\\Pictures\\GTA_Screenshots";
pub const DEFAULT_PREFIX: &str = "GTA6_";

/// A hotkey: its action name, default binding, and what to use if the default is taken by
/// another action of this mod (an older install may have put the menu there).
pub struct Hotkey {
    pub action: &'static str,
    pub default: &'static str,
    pub fallbacks: &'static [&'static str],
}

// Plain keys that neither Keyboard and Mouse Settings, the game, VIper nor another store mod uses:
// no Ctrl / Shift / Alt chord (Keyboard and Mouse Settings binds Ctrl = dive, Shift = sprint,
// Alt = switch shoulder), and no bare F5-F12 (the launcher hands them out as mods' menu keys).
pub const KEY_SNAP_PHOTO: Hotkey = Hotkey {
    action: "snap_photo",
    // Not NumpadDivide (0.2.4): the Local Music Player mod plays / pauses on it.
    default: "X",
    fallbacks: &[],
};
pub const KEY_RECORD_REEL: Hotkey = Hotkey {
    action: "record_reel",
    default: "NumpadMultiply",
    fallbacks: &[],
};
pub const KEY_SCREENSHOT: Hotkey = Hotkey {
    action: "take_screenshot",
    default: "Pause",
    fallbacks: &[],
};
pub const KEY_CLEAN_FRAME: Hotkey = Hotkey {
    action: "clean_frame",
    default: "NumpadDecimal",
    fallbacks: &[],
};

/// Earlier versions wrote their defaults (0.2.0 also the merged mods' defaults it carried over,
/// 0.2.0-0.2.3 a fallback when the default was taken, 0.2.4 Snap Photo on NumpadDivide) into the config, where they look like
/// the player's own. A key still on one of these moves to today's default once: each row applies
/// while `[mod] keys_version` is below its version (F12 / F9 were moved by 0.2.1 already, so after
/// that they are the player's choice).
const OLD_DEFAULTS: [(&str, u32, &[&str]); 6] = [
    ("snap_photo", 4, &["Alt+K", "NumpadDivide"]),
    ("record_reel", 3, &["Alt+R"]),
    ("take_screenshot", 2, &["F12"]),
    ("take_screenshot", 3, &["Ctrl+F12", "Alt+F12", "Ctrl+Shift+F12"]),
    ("clean_frame", 2, &["F9"]),
    ("clean_frame", 3, &["Ctrl+F9", "Alt+F9", "Ctrl+Shift+F9"]),
];
const KEYS_VERSION: u32 = 4;
pub const HOTKEYS: [&Hotkey; 4] = [&KEY_SNAP_PHOTO, &KEY_RECORD_REEL, &KEY_SCREENSHOT, &KEY_CLEAN_FRAME];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Bmp,
}

impl ImageFormat {
    pub fn parse(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("bmp") {
            Self::Bmp
        } else {
            Self::Png
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Bmp => "bmp",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG (lossless)",
            Self::Bmp => "BMP (24-bit)",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::Png => Self::Bmp,
            Self::Bmp => Self::Png,
        }
    }
}

/// What Clean frame removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameMode {
    Both,
    DofOnly,
    VignetteOnly,
}

impl FrameMode {
    pub fn from_flags(no_dof: bool, no_vignette: bool) -> Self {
        match (no_dof, no_vignette) {
            (true, false) => Self::DofOnly,
            (false, true) => Self::VignetteOnly,
            _ => Self::Both,
        }
    }
    pub fn flags(self) -> (bool, bool) {
        match self {
            Self::Both => (true, true),
            Self::DofOnly => (true, false),
            Self::VignetteOnly => (false, true),
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Both => Self::DofOnly,
            Self::DofOnly => Self::VignetteOnly,
            Self::VignetteOnly => Self::Both,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Both => "Depth of field + vignette",
            Self::DofOnly => "Depth of field only",
            Self::VignetteOnly => "Vignette only",
        }
    }
    /// The timecycle modifier that does it (defined in `clean_frame.rs`).
    pub fn modifier(self) -> &'static str {
        match self {
            Self::Both => "viper_ndv_both",
            Self::DofOnly => "viper_ndv_no_dof",
            Self::VignetteOnly => "viper_ndv_no_vignette",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub snapmatic: bool,
    pub screenshots: bool,
    pub clean_frame: bool,
    pub output_dir: String,
    pub format: ImageFormat,
    pub prefix: String,
    pub shutter_sound: bool,
    pub toast_notifications: bool,
    pub frame_mode: FrameMode,
    pub cinematic: CinematicSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            snapmatic: true,
            screenshots: true,
            clean_frame: false,
            output_dir: DEFAULT_OUTPUT_DIR.to_string(),
            format: ImageFormat::Png,
            prefix: DEFAULT_PREFIX.to_string(),
            shutter_sound: true,
            toast_notifications: true,
            frame_mode: FrameMode::Both,
            cinematic: CinematicSettings::default(),
        }
    }
}

/// `[mod] key`, or the same key under `[settings]` (an old hand-written section).
fn get<'a>(cfg: &'a Config, key: &str) -> Option<&'a str> {
    cfg.get(&format!("mod.{key}")).or_else(|| cfg.get(&format!("settings.{key}")))
}

fn has(cfg: &Config, key: &str) -> bool {
    get(cfg, key).is_some()
}

fn bool_str(v: bool) -> &'static str {
    if v {
        "true"
    } else {
        "false"
    }
}

/// Strips characters Windows doesn't allow in file names; empty becomes the default prefix.
pub fn sanitize_prefix(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.trim().chars() {
        if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            continue;
        }
        out.push(c);
        if out.len() >= 32 {
            break;
        }
    }
    if out.is_empty() {
        DEFAULT_PREFIX.to_string()
    } else {
        out
    }
}

impl Settings {
    /// Reads settings through a lookup of `[mod]` keys (missing keys keep their defaults).
    pub fn from_lookup<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        let mut s = Self::default();
        let flag = |key: &str, dflt: bool| get(key).and_then(config::parse_bool).unwrap_or(dflt);
        s.snapmatic = flag("snapmatic", s.snapmatic);
        s.screenshots = flag("screenshots", s.screenshots);
        s.clean_frame = flag("clean_frame", s.clean_frame);
        s.shutter_sound = flag("shutter_sound", s.shutter_sound);
        s.toast_notifications = flag("toast_notifications", s.toast_notifications);
        if let Some(dir) = get("output_dir").map(str::trim).filter(|d| !d.is_empty()) {
            s.output_dir = dir.to_string();
        }
        if let Some(fmt) = get("format") {
            s.format = ImageFormat::parse(fmt);
        }
        if let Some(prefix) = get("prefix").map(str::trim).filter(|p| !p.is_empty()) {
            s.prefix = sanitize_prefix(prefix);
        }
        s.frame_mode = FrameMode::from_flags(flag("disable_dof", true), flag("disable_vignette", true));
        let num = |key: &str, dflt: f32, lo: f32, hi: f32| -> f32 {
            get(key)
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(lo, hi))
                .unwrap_or(dflt)
        };
        if let Some(m) = get("freecam_mode") {
            s.cinematic.flight_mode = FlightMode::parse(m);
        }
        s.cinematic.speed_mult = num("drone_speed", s.cinematic.speed_mult, 0.25, 4.0);
        s.cinematic.accel = num("drone_accel", s.cinematic.accel, 1.0, 20.0);
        s.cinematic.linear_damping = num("drone_linear_damping", s.cinematic.linear_damping, 0.5, 12.0);
        s.cinematic.angular_damping = num("drone_angular_damping", s.cinematic.angular_damping, 1.0, 16.0);
        if let Some(sh) = get("camera_shake") {
            s.cinematic.shake = ShakePreset::parse(sh);
        }
        if let Some(ea) = get("dolly_easing") {
            s.cinematic.dolly_easing = DollyEasing::parse(ea);
        }
        s.cinematic.dolly_speed = num("dolly_speed", s.cinematic.dolly_speed, 0.25, 4.0);
        s.cinematic.dolly_loop = flag("dolly_loop", s.cinematic.dolly_loop);
        s.cinematic.dolly_hide_hud = flag("dolly_hide_hud", s.cinematic.dolly_hide_hud);
        s.cinematic.default_segment_secs = num("dolly_segment_secs", s.cinematic.default_segment_secs, 0.5, 30.0);
        s
    }

    pub fn from_config(cfg: &Config) -> Self {
        Self::from_lookup(|k| get(cfg, k))
    }

    /// Writes every setting into `[mod]` of `cfg` (other entries stay).
    pub fn write_into(&self, cfg: &mut Config) {
        let (no_dof, no_vignette) = self.frame_mode.flags();
        cfg.set("mod.snapmatic", bool_str(self.snapmatic));
        cfg.set("mod.screenshots", bool_str(self.screenshots));
        cfg.set("mod.clean_frame", bool_str(self.clean_frame));
        cfg.set("mod.output_dir", &self.output_dir);
        cfg.set("mod.format", self.format.as_str());
        cfg.set("mod.prefix", &self.prefix);
        cfg.set("mod.shutter_sound", bool_str(self.shutter_sound));
        cfg.set("mod.toast_notifications", bool_str(self.toast_notifications));
        cfg.set("mod.disable_dof", bool_str(no_dof));
        cfg.set("mod.disable_vignette", bool_str(no_vignette));
        let c = &self.cinematic;
        cfg.set("mod.freecam_mode", c.flight_mode.as_str());
        cfg.set("mod.drone_speed", &format!("{:.2}", c.speed_mult));
        cfg.set("mod.drone_accel", &format!("{:.1}", c.accel));
        cfg.set("mod.drone_linear_damping", &format!("{:.1}", c.linear_damping));
        cfg.set("mod.drone_angular_damping", &format!("{:.1}", c.angular_damping));
        cfg.set("mod.camera_shake", c.shake.as_str());
        cfg.set("mod.dolly_easing", c.dolly_easing.as_str());
        cfg.set("mod.dolly_speed", &format!("{:.2}", c.dolly_speed));
        cfg.set("mod.dolly_loop", bool_str(c.dolly_loop));
        cfg.set("mod.dolly_hide_hud", bool_str(c.dolly_hide_hud));
        cfg.set("mod.dolly_segment_secs", &format!("{:.1}", c.default_segment_secs));
    }
}

/// Whether `binding` shares a key chord with another `[keys]` entry of `cfg` than `action`.
/// Whether `value` binds exactly the keys of `old` (so `alt+k` matches `Alt+K`).
fn same_binding(value: &str, old: &str) -> bool {
    match (parse_bindings(value), parse_bindings(old)) {
        (Ok(a), Ok(b)) => !a.is_empty() && a == b,
        _ => false,
    }
}

fn binding_taken(cfg: &Config, action: &str, binding: &str) -> bool {
    let Ok(want) = parse_bindings(binding) else { return true };
    cfg.section(config::SECTION_KEYS)
        .into_iter()
        .any(|(k, v)| !k.eq_ignore_ascii_case(action) && parse_bindings(v).is_ok_and(|have| have.iter().any(|c| want.contains(c))))
}

/// Brings this mod's config text up to date and returns the new text if it changed:
///
/// 1. Settings and hotkeys the merged mods had (`legacy_shot`: Screenshot Mod's config,
///    `legacy_frame`: No DoF & Vignette's) are copied where this config has none yet.
/// 2. Every other missing setting and hotkey gets its default. A new hotkey whose binding is
///    already used by another action here (an old auto-assigned menu key, say) takes the first
///    free fallback instead.
///
/// After one run every key is present, so the old configs are never read again: it is safe to run
/// on every start.
pub fn migrate_and_seed(ours: &str, legacy_shot: Option<&str>, legacy_frame: Option<&str>) -> Option<String> {
    let (mut cfg, _) = Config::parse(ours);
    let before = cfg.to_toml();

    // Screenshot Mod: the same setting names, and its `take_screenshot` hotkey.
    if let Some(text) = legacy_shot {
        let (old, _) = Config::parse(text);
        for key in ["output_dir", "format", "prefix", "shutter_sound", "toast_notifications"] {
            if let (false, Some(v)) = (has(&cfg, key), get(&old, key)) {
                cfg.set(&format!("mod.{key}"), v);
            }
        }
        if let (None, Some(v)) = (cfg.get("keys.take_screenshot"), old.get("keys.take_screenshot")) {
            if !binding_taken(&cfg, KEY_SCREENSHOT.action, v) || v.trim().eq_ignore_ascii_case("none") {
                cfg.set("keys.take_screenshot", v);
            }
        }
    }

    // No DoF & Vignette: it ran whenever installed unless both effects were set to stay.
    if let Some(text) = legacy_frame {
        let (old, _) = Config::parse(text);
        let no_dof = get(&old, "disable_dof").and_then(config::parse_bool).unwrap_or(true);
        let no_vignette = get(&old, "disable_vignette").and_then(config::parse_bool).unwrap_or(true);
        if !has(&cfg, "clean_frame") {
            cfg.set("mod.clean_frame", bool_str(no_dof || no_vignette));
        }
        if no_dof || no_vignette {
            if !has(&cfg, "disable_dof") {
                cfg.set("mod.disable_dof", bool_str(no_dof));
            }
            if !has(&cfg, "disable_vignette") {
                cfg.set("mod.disable_vignette", bool_str(no_vignette));
            }
        }
        if let (None, Some(v)) = (cfg.get("keys.clean_frame"), old.get("keys.toggle")) {
            if !binding_taken(&cfg, KEY_CLEAN_FRAME.action, v) || v.trim().eq_ignore_ascii_case("none") {
                cfg.set("keys.clean_frame", v);
            }
        }
    }

    // Keys still on an earlier version's default move to the new ones (once): the key is removed
    // here and gets today's default below.
    let done = cfg.get("mod.keys_version").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
    if done < KEYS_VERSION {
        for (action, before, olds) in OLD_DEFAULTS {
            let key = format!("keys.{action}");
            if done < before && cfg.get(&key).is_some_and(|v| olds.iter().any(|o| same_binding(v, o))) {
                cfg.remove(&key);
            }
        }
        cfg.set("mod.keys_version", &KEYS_VERSION.to_string());
    }

    // Defaults for everything still missing.
    let defaults = {
        let mut d = Config::default();
        Settings::default().write_into(&mut d);
        d
    };
    for (k, v) in defaults.section(config::SECTION_MOD) {
        if !has(&cfg, k) {
            cfg.set(&format!("mod.{k}"), v);
        }
    }
    for hk in HOTKEYS {
        let key = format!("keys.{}", hk.action);
        if cfg.get(&key).is_some() {
            continue;
        }
        let pick = core::iter::once(hk.default)
            .chain(hk.fallbacks.iter().copied())
            .find(|b| !binding_taken(&cfg, hk.action, b))
            .unwrap_or("none");
        cfg.set(&key, pick);
    }

    let after = cfg.to_toml();
    (after != before || ours.trim().is_empty()).then_some(after)
}

/// The binding an action has from now on, when it differs from the one this start's bindings were
/// read from (`None` otherwise).
///
/// The launcher embeds the config into the game when it starts it, before this mod runs, so the
/// keys of this start come from the file as it was then. A key that [`migrate_and_seed`] has just
/// moved off an old default would stay on that default until the next start; with the binding
/// returned here the action is registered on its new key at once.
pub fn moved_binding(embedded: Option<&str>, now: Option<&str>) -> Option<Vec<Chord>> {
    let (was, now) = (embedded?.trim(), now?.trim());
    if was.eq_ignore_ascii_case(now) {
        return None;
    }
    parse_bindings(now).ok()
}

/// The bindings to show in the menu, by action (`"none"` when unbound).
pub fn key_label(cfg: &Config, hk: &Hotkey) -> String {
    let v = cfg.get(&format!("keys.{}", hk.action)).map(str::trim).unwrap_or(hk.default);
    let first = v.split(',').next().unwrap_or("").trim();
    if first.is_empty() || first.eq_ignore_ascii_case("none") {
        return "no key".to_string();
    }
    pretty_key(first)
}

/// A key name as the player reads it: `Num /` for `NumpadDivide`, `Num 7` for `Numpad7`.
pub fn pretty_key(name: &str) -> String {
    let n = name.trim();
    let lower = n.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("numpad").or_else(|| lower.strip_prefix("num")) {
        let sym = match rest {
            "divide" | "slash" => "/",
            "multiply" | "star" => "*",
            "subtract" | "minus" => "-",
            "add" | "plus" => "+",
            "decimal" | "dot" => ".",
            d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => d,
            _ => return n.to_string(),
        };
        return format!("Num {sym}");
    }
    n.to_string()
}

// ---------------------------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------------------------

/// Where this mod's config lives: the game executable's folder, and its parent when the mod is
/// installed there (the executable may run from a `.viper-rt-*` folder inside the game folder).
pub fn base_dirs() -> Vec<String> {
    let mut out = Vec::new();
    let dir = crate::platform::exe_dir();
    if dir.is_empty() {
        return out;
    }
    if let Some(parent) = crate::platform::parent_dir(&dir) {
        if crate::platform::path_exists(&crate::platform::join_path(&parent, DLL_REL)) {
            out.push(parent);
        }
    }
    out.push(dir);
    out
}

/// Whether `rel` (relative to the game folder) exists in any base folder.
pub fn exists_in_base(rel: &str) -> bool {
    base_dirs()
        .iter()
        .any(|d| crate::platform::path_exists(&crate::platform::join_path(d, rel)))
}

fn read_rel(base: &str, rel: &str) -> Option<String> {
    crate::platform::read_text(&crate::platform::join_path(base, rel), 64 * 1024)
}

/// Runs [`migrate_and_seed`] on the config in each base folder and returns the parsed config of
/// the first (the game folder's, which the launcher writes).
pub fn load_and_migrate() -> Option<Config> {
    let mut first: Option<Config> = None;
    for base in base_dirs() {
        if !crate::platform::path_exists(&crate::platform::join_path(&base, "mods")) {
            continue;
        }
        let ours = read_rel(&base, TOML_REL).unwrap_or_default();
        let shot = read_rel(&base, LEGACY_SHOT_TOML);
        let frame = read_rel(&base, LEGACY_FRAME_TOML);
        let text = match migrate_and_seed(&ours, shot.as_deref(), frame.as_deref()) {
            Some(updated) => {
                if !crate::platform::write_bytes(&crate::platform::join_path(&base, TOML_REL), updated.as_bytes()) {
                    viper::log!("photo-screenshot: could not write {TOML_REL}");
                } else if shot.is_some() || frame.is_some() {
                    viper::log!("photo-screenshot: settings of the merged mods carried over into {TOML_REL}");
                }
                updated
            }
            None => ours,
        };
        if first.is_none() {
            first = Some(Config::parse(&text).0);
        }
    }
    first
}

/// Saves changed settings into the config in every base folder (hotkeys and other entries stay).
pub fn persist(settings: &Settings) {
    for base in base_dirs() {
        if !crate::platform::path_exists(&crate::platform::join_path(&base, "mods")) {
            continue;
        }
        let path = crate::platform::join_path(&base, TOML_REL);
        let (mut cfg, _) = Config::parse(&crate::platform::read_text(&path, 64 * 1024).unwrap_or_default());
        settings.write_into(&mut cfg);
        let _ = crate::platform::write_bytes(&path, cfg.to_toml().as_bytes());
    }
}
