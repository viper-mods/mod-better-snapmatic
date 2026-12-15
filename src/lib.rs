//! Photo & Screenshot (`viper_better_snapmatic`): one mod for taking pictures in GTA VI.
//!
//! - **Screenshots** (`take_screenshot`, `Pause`): the game window at full resolution as PNG or BMP,
//!   saved with a timestamped name to a folder set on the launcher's setup page.
//! - **Snapmatic** (`snap_photo` `X`, `record_reel` `NumpadMultiply`): photos and short Reels posted to
//!   Jason's or Lucia's profile, sent to contacts for reactions, browsed in the menu and in
//!   `mods\viper-snapmatic\gallery.html`.
//! - **Clean frame** (`clean_frame`, `NumpadDecimal`): turns off depth of field and/or the vignette.
//!
//! Each part has its own on/off switch (menu, setup page, or `[mod]` in the config). This mod
//! replaces Screenshot Mod and No DoF & Vignette; their settings are carried over on first start
//! (see `settings.rs`).

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

mod cinematic;
mod clean_frame;
mod encode;
mod feed;
mod gallery;
mod menu;
mod platform;
mod screenshot;
mod settings;
mod snapmatic;

use alloc::rc::Rc;
use alloc::string::String;
use core::cell::RefCell;

use viper::audio;
use viper::{Chord, Flow, Game, Key, Mod};
use viper_rt::config::Config;

use cinematic::CinematicState;
use clean_frame::CleanFrame;
use settings::{FrameMode, Settings, HOTKEYS};
use snapmatic::SnapmaticState;

#[cfg(not(test))]
viper::register!(register);

pub(crate) const MOD_VERSION: &str = env!("CARGO_PKG_VERSION");

/// HUD frontend sound set and the confirm / error cues.
const MENU_SOUNDS: u32 = 0xC39B_8368;
const SOUND_OK: u32 = 0x2290_93E8;
const SOUND_NO: u32 = 0x9437_2832;

/// How often Snapmatic captures Reel frames and delivers contact reactions.
const TICK_INTERVAL_MS: u64 = 200;
/// Camera tick cadence for smooth 60 Hz Drone FreeCam, Entity Follow, and Spline Dolly playback.
const CAMERA_TICK_MS: u64 = 16;

pub(crate) fn play_sound(g: &Game<'_>, ok: bool) {
    let _ = audio::play_frontend(g, MENU_SOUNDS, if ok { SOUND_OK } else { SOUND_NO });
}

/// The bound keys, as the menu shows them (`snap`, `reel`, `shot`, `frame`).
pub(crate) struct KeyLabels([String; 4]);

impl KeyLabels {
    fn defaults() -> Self {
        Self(HOTKEYS.map(|h| settings::pretty_key(h.default)))
    }
    fn from_config(cfg: &viper_rt::config::Config) -> Self {
        Self(HOTKEYS.map(|h| settings::key_label(cfg, h)))
    }
    pub fn snap(&self) -> &str {
        &self.0[0]
    }
    pub fn reel(&self) -> &str {
        &self.0[1]
    }
    pub fn shot(&self) -> &str {
        &self.0[2]
    }
    pub fn frame(&self) -> &str {
        &self.0[3]
    }
}

pub(crate) struct App {
    pub settings: Settings,
    pub keys: KeyLabels,
    pub snap: SnapmaticState,
    pub shots: screenshot::Session,
    pub frame: CleanFrame,
    pub cinematic: CinematicState,
    pub menu_open: bool,
    /// The old Screenshot Mod / No DoF & Vignette DLL is still installed: that part stays idle
    /// here so one key press doesn't save two screenshots or fight over the modifier.
    pub legacy_shot: bool,
    pub legacy_frame: bool,
}

pub(crate) type Shared = Rc<RefCell<App>>;

impl App {
    /// The Clean frame modifier that should be on now, if any.
    pub fn frame_wish(&self) -> Option<FrameMode> {
        (self.settings.clean_frame && !self.legacy_frame).then_some(self.settings.frame_mode)
    }

    pub fn take_screenshot(&mut self, g: &Game<'_>) {
        if self.legacy_shot {
            let _ = g.notify("Screenshots: remove the old Screenshot Mod first (it still takes them).");
            return;
        }
        let Self { settings, shots, .. } = self;
        screenshot::take(g, settings, shots);
    }

    /// Turns Snapmatic on or off (a Reel being recorded is posted first).
    pub fn set_snapmatic(&mut self, g: &Game<'_>, on: bool) {
        if !on && self.snap.recording.is_some() {
            self.snap.finish_reel(g);
        }
        self.settings.snapmatic = on;
    }
}

/// Puts the Clean frame modifier in the state the settings ask for.
pub(crate) fn apply_frame(app: &Shared, g: &Game<'_>) {
    let want = app.borrow().frame_wish();
    let again = app.clone();
    let r = app.borrow_mut().frame.set(g, want, move |_| again.borrow().frame_wish());
    if let Err(e) = r {
        viper::log!("photo-screenshot: clean frame: {e}");
    }
}

/// Plays the "needs this part on" feedback.
pub(crate) fn part_off(g: &Game<'_>, part: &str) {
    play_sound(g, false);
    let _ = g.notify(&alloc::format!("{part} is off. Turn it on in the Photo & Screenshot menu."));
}

/// Registers `action` on `default` (or the player's binding), or, when the one-time key
/// migration has just moved its key, on the moved key at once: under a name used only for this
/// start, since the config this start was given still binds the action's own name to the old key.
/// The name is never written anywhere, so the config and Key Bindings only ever see `action`.
fn action_now<F>(m: &mut Mod, migrated: Option<&Config>, action: &str, default: Chord, run: F)
where
    F: FnMut(&Game<'_>) -> viper::Result<()> + 'static,
{
    let now = migrated.and_then(|c| c.get(&alloc::format!("keys.{action}")));
    match settings::moved_binding(m.key_setting(action), now) {
        Some(chords) => {
            viper::log!(
                "photo-screenshot: `{action}` moved from {} to {} (the old default)",
                m.key_setting(action).unwrap_or("").trim(),
                now.unwrap_or("").trim()
            );
            m.action(&alloc::format!("{action}_moved"), chords, run);
        }
        None => {
            m.action(action, default, run);
        }
    }
}

fn register(m: &mut Mod) {
    m.author("VIper Community");
    m.description(
        "Screenshots, Snapmatic photos and Reels, Clean Frame, Drone-physics FreeCam, Entity Follow, and Keyframed Cinematic Dolly tracks.",
    );

    let initial = Settings::from_lookup(|k| m.setting(k));
    let app: Shared = Rc::new(RefCell::new(App {
        settings: initial,
        keys: KeyLabels::defaults(),
        snap: SnapmaticState::default(),
        shots: screenshot::Session::default(),
        frame: CleanFrame::default(),
        cinematic: CinematicState::default(),
        menu_open: false,
        legacy_shot: false,
        legacy_frame: false,
    }));

    m.mod_menu(menu::PhotoMenu { app: app.clone() });

    // The one-time key migration runs here, before the actions are bound, so a key it moves
    // works on its new binding from this start on (on_start then finds nothing left to do).
    let migrated = settings::load_and_migrate();

    let a = app.clone();
    action_now(m, migrated.as_ref(), "take_screenshot", Chord::new(Key::Pause), move |g| {
        let mut st = a.borrow_mut();
        // With the old Screenshot Mod still installed, its own hotkey takes the picture.
        if st.settings.screenshots && !st.legacy_shot {
            st.take_screenshot(g);
        }
        Ok(())
    });

    let a = app.clone();
    action_now(m, migrated.as_ref(), "snap_photo", Chord::new(Key::X), move |g| {
        let mut st = a.borrow_mut();
        if st.settings.snapmatic {
            st.snap.snap_photo(g);
        }
        Ok(())
    });

    let a = app.clone();
    action_now(m, migrated.as_ref(), "record_reel", Chord::new(Key::NumpadMultiply), move |g| {
        let mut st = a.borrow_mut();
        if st.settings.snapmatic {
            st.snap.toggle_reel(g);
        }
        Ok(())
    });

    let a = app.clone();
    action_now(m, migrated.as_ref(), "clean_frame", Chord::new(Key::NumpadDecimal), move |g| {
        // With the old No DoF & Vignette mod still installed, its own hotkey does this.
        if a.borrow().legacy_frame {
            return Ok(());
        }
        let on = {
            let mut st = a.borrow_mut();
            st.settings.clean_frame = !st.settings.clean_frame;
            settings::persist(&st.settings);
            st.settings.clean_frame
        };
        apply_frame(&a, g);
        let label = if on {
            a.borrow().settings.frame_mode.label()
        } else {
            "game default"
        };
        let _ = g.notify(&alloc::format!("Clean frame {}: {label}", if on { "on" } else { "off" }));
        Ok(())
    });

    let a = app.clone();
    m.unbound_action("toggle_freecam", move |g| {
        let mut st = a.borrow_mut();
        if st.cinematic.active {
            st.cinematic.exit_freecam(g, 250);
            let _ = g.notify("Drone FreeCam off");
        } else {
            match st.cinematic.enter_freecam(g) {
                Ok(()) => {
                    let _ = g.notify("Drone FreeCam active (WASD fly, Arrows look, Q/E roll, Z/C zoom, K drop keyframe, P play dolly)");
                }
                Err(e) => {
                    let _ = g.notify(&alloc::format!("Drone FreeCam: {e}"));
                }
            }
        }
        Ok(())
    });

    let a = app.clone();
    m.on_start(move |g| {
        {
            let mut st = a.borrow_mut();
            if let Some(cfg) = settings::load_and_migrate() {
                st.settings = Settings::from_config(&cfg);
                st.keys = KeyLabels::from_config(&cfg);
            }
            st.legacy_shot = settings::exists_in_base(settings::LEGACY_SHOT_DLL);
            st.legacy_frame = settings::exists_in_base(settings::LEGACY_FRAME_DLL);
            st.snap.game_dir = platform::resolve_game_dir();
            st.snap.load_store(g);
            st.snap.load_feed_from_disk();
            st.cinematic.load_tracks(g);
            if st.snap.save_gallery_html {
                st.snap.persist_feed_and_gallery();
            }
            if st.legacy_shot {
                viper::log!("photo-screenshot: the old Screenshot Mod is installed; screenshots stay with it until it is removed");
            }
            if st.legacy_frame {
                viper::log!("photo-screenshot: the old No DoF & Vignette mod is installed; Clean frame stays idle until it is removed");
            }
            let s = &st.settings;
            viper::log!(
                "photo-screenshot v{MOD_VERSION}: started (snapmatic={} posts={}, screenshots={} dir='{}' format={}, clean_frame={} {:?})",
                s.snapmatic,
                st.snap.feed.posts.len(),
                s.screenshots,
                screenshot::output_dir(s),
                s.format.as_str(),
                s.clean_frame,
                s.frame_mode,
            );
        }
        apply_frame(&a, g);

        let t = a.clone();
        g.every(TICK_INTERVAL_MS, move |g| {
            let mut st = t.borrow_mut();
            if st.settings.snapmatic {
                st.snap.tick(g);
            }
            Ok(Flow::Continue)
        });

        let c = a.clone();
        g.every(CAMERA_TICK_MS, move |g| {
            let mut st = c.borrow_mut();
            if st.cinematic.active {
                let cfg = st.settings.cinematic.clone();
                let menu_open = st.menu_open;
                st.cinematic.tick(g, &cfg, menu_open);
            }
            Ok(Flow::Continue)
        });

        Ok(())
    });

    let a = app;
    m.on_unload(move |g| {
        let mut st = a.borrow_mut();
        st.cinematic.exit_freecam(g, 0);
        st.snap.shutdown(g);
        st.frame.unload(g);
        viper::log!("photo-screenshot v{MOD_VERSION}: unloaded");
        Ok(())
    });
}

#[cfg(test)]
mod tests;
