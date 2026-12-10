//! Snapmatic: photos and short Reels posted to Jason's or Lucia's profile, contact reactions, and
//! `mods\viper-snapmatic\feed.json` + `gallery.html` next to the game.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use viper::Game;

use crate::encode::{downscale_bgra, encode_bmp_24};
use crate::feed::{
    generate_caption, initial_likes, CaptionStyle, PostKind, ProfileId, ReactionQueue, SnapmaticFeed, SnapmaticPost,
    DEFAULT_REEL_DURATION_IDX, REEL_DURATIONS_SECS, REEL_FRAME_INTERVAL_MS,
};
use crate::gallery::render_gallery_html;
use crate::platform::{capture_window_bgra, delete_path, ensure_dir_all, join_path, read_bytes, write_bytes};
use crate::play_sound;

/// Largest width of a Snapmatic photo (keeps the BMPs quick to write).
const PHOTO_MAX_WIDTH: u32 = 1280;
/// Largest width of a Reel frame (keeps the 400 ms frame capture smooth).
const REEL_MAX_WIDTH: u32 = 640;

/// Data folders under the game folder.
const SNAPMATIC_DIR_REL: &str = "mods\\viper-snapmatic";
const SNAPMATIC_MEDIA_REL: &str = "mods\\viper-snapmatic\\media";

/// Largest `feed.json` read (4 MiB).
const MAX_FEED_JSON_BYTES: usize = 4 * 1024 * 1024;

// Store keys (`g.store()`), unchanged since v0.1.0.
const KEY_AUTO_SEND_PARTNER: &str = "snapmatic.auto_send_partner";
const KEY_REEL_DURATION_IDX: &str = "snapmatic.reel_duration_idx";
const KEY_CAPTION_STYLE_IDX: &str = "snapmatic.caption_style_idx";
const KEY_SAVE_GALLERY_HTML: &str = "snapmatic.save_gallery_html";

/// The window, downscaled to `max_width` and encoded as a 24-bit BMP.
fn capture_bmp(max_width: u32) -> Option<Vec<u8>> {
    let (w, h, bgra) = capture_window_bgra()?;
    let (w, h, scaled) = downscale_bgra(w, h, &bgra, max_width)?;
    encode_bmp_24(w, h, &scaled)
}

pub struct ActiveReel {
    post_id: u64,
    profile: ProfileId,
    pub started_ms: u64,
    last_frame_ms: u64,
    max_duration_ms: u64,
    frames: Vec<String>,
    clock: String,
    hour: u32,
    x: f32,
    y: f32,
    z: f32,
    heading: f32,
}

pub struct SnapmaticState {
    // Persisted settings
    pub auto_send_partner: bool,
    pub reel_duration_idx: usize,
    pub caption_style: CaptionStyle,
    pub save_gallery_html: bool,

    // Runtime paths & feed
    pub game_dir: Option<String>,
    pub feed: SnapmaticFeed,
    pub reactions: ReactionQueue,
    pub recording: Option<ActiveReel>,

    // Menu navigation selection
    pub selected_post_id: Option<u64>,
    pub profile_list_ids: Vec<u64>,
    pub active_profile_page: ProfileId,
}

impl Default for SnapmaticState {
    fn default() -> Self {
        Self {
            auto_send_partner: false,
            reel_duration_idx: DEFAULT_REEL_DURATION_IDX,
            caption_style: CaptionStyle::AutoLocation,
            save_gallery_html: true,
            game_dir: None,
            feed: SnapmaticFeed::default(),
            reactions: ReactionQueue::default(),
            recording: None,
            selected_post_id: None,
            profile_list_ids: Vec::new(),
            active_profile_page: ProfileId::Jason,
        }
    }
}

impl SnapmaticState {
    pub fn reel_max_secs(&self) -> u32 {
        REEL_DURATIONS_SECS[self.reel_duration_idx.min(REEL_DURATIONS_SECS.len() - 1)]
    }

    pub fn cycle_reel_duration(&mut self) {
        self.reel_duration_idx = (self.reel_duration_idx + 1) % REEL_DURATIONS_SECS.len();
    }

    pub fn snapmatic_dir(&self) -> Option<String> {
        self.game_dir.as_deref().map(|d| join_path(d, SNAPMATIC_DIR_REL))
    }

    pub fn media_dir(&self) -> Option<String> {
        self.game_dir.as_deref().map(|d| join_path(d, SNAPMATIC_MEDIA_REL))
    }

    pub fn ensure_dirs(&self) -> bool {
        let Some(base) = self.snapmatic_dir() else {
            return false;
        };
        let Some(media) = self.media_dir() else {
            return false;
        };
        ensure_dir_all(&base) && ensure_dir_all(&media)
    }

    pub fn load_store(&mut self, g: &Game<'_>) {
        let s = g.store();
        if let Some(v) = s.get_bool(KEY_AUTO_SEND_PARTNER) {
            self.auto_send_partner = v;
        }
        if let Some(v) = s.get_i64(KEY_REEL_DURATION_IDX) {
            let idx = (v.max(0) as usize).min(REEL_DURATIONS_SECS.len() - 1);
            self.reel_duration_idx = idx;
        }
        if let Some(v) = s.get_i64(KEY_CAPTION_STYLE_IDX) {
            self.caption_style = CaptionStyle::from_index(v.max(0) as usize);
        }
        if let Some(v) = s.get_bool(KEY_SAVE_GALLERY_HTML) {
            self.save_gallery_html = v;
        }
    }

    pub fn save_store(&self, g: &Game<'_>) {
        let s = g.store();
        let _ = s.set(KEY_AUTO_SEND_PARTNER, self.auto_send_partner);
        let _ = s.set(KEY_REEL_DURATION_IDX, self.reel_duration_idx as i64);
        let _ = s.set(KEY_CAPTION_STYLE_IDX, self.caption_style.index() as i64);
        let _ = s.set(KEY_SAVE_GALLERY_HTML, self.save_gallery_html);
    }

    pub fn load_feed_from_disk(&mut self) {
        let Some(dir) = self.snapmatic_dir() else {
            return;
        };
        let path = join_path(&dir, "feed.json");
        if let Some(bytes) = read_bytes(&path, MAX_FEED_JSON_BYTES) {
            if let Ok(text) = String::from_utf8(bytes) {
                if let Some(parsed) = SnapmaticFeed::from_json(&text) {
                    self.feed = parsed;
                }
            }
        }
    }

    pub fn persist_feed_and_gallery(&self) {
        if !self.ensure_dirs() {
            return;
        }
        let Some(dir) = self.snapmatic_dir() else {
            return;
        };
        let json = self.feed.to_json();
        let feed_path = join_path(&dir, "feed.json");
        let _ = write_bytes(&feed_path, json.as_bytes());

        if self.save_gallery_html {
            let html = render_gallery_html(&self.feed);
            let gallery_path = join_path(&dir, "gallery.html");
            let _ = write_bytes(&gallery_path, html.as_bytes());
        }
    }

    pub fn detect_profile(&self, g: &Game<'_>) -> ProfileId {
        if let Ok(me) = g.player() {
            if let Ok(model) = me.model() {
                return ProfileId::from_model_hash(model.hash());
            }
        }
        ProfileId::LeonidaLocal
    }

    pub fn player_snapshot(&self, g: &Game<'_>) -> (ProfileId, f32, f32, f32, f32, String, u32) {
        let profile = self.detect_profile(g);
        let (x, y, z, heading) = g
            .player()
            .ok()
            .map(|me| {
                let p = me.position().unwrap_or_default();
                let h = me.heading().unwrap_or(0.0);
                (p.x, p.y, p.z, h)
            })
            .unwrap_or((0.0, 0.0, 0.0, 0.0));
        let (hour, min, _) = g.clock_time();
        let clock = format!("{:02}:{:02}", hour % 24, min % 60);
        (profile, x, y, z, heading, clock, hour % 24)
    }

    /// Captures a single photo and posts it immediately to the active protagonist's Snapmatic profile.
    pub fn snap_photo(&mut self, g: &Game<'_>) {
        let now_ms = g.now_ms();
        let (profile, x, y, z, heading, clock, hour) = self.player_snapshot(g);
        let post_id = self.feed.alloc_id();

        let mut media_files = Vec::new();
        if self.ensure_dirs() {
            if let Some(bmp) = capture_bmp(PHOTO_MAX_WIDTH) {
                if let Some(media_dir) = self.media_dir() {
                    let fname = format!("snap_{post_id}.bmp");
                    let full = join_path(&media_dir, &fname);
                    if write_bytes(&full, &bmp) {
                        media_files.push(format!("media/{fname}"));
                    }
                }
            }
        }

        let caption = generate_caption(self.caption_style, profile, PostKind::Photo, x, y, hour, post_id);
        let likes = initial_likes(post_id, PostKind::Photo, now_ms);
        let post = SnapmaticPost {
            id: post_id,
            profile,
            kind: PostKind::Photo,
            media_files,
            caption,
            clock,
            x,
            y,
            z,
            heading,
            likes,
            reactions: Vec::new(),
        };
        self.feed.add_post(post);
        self.persist_feed_and_gallery();

        play_sound(g, true);
        let _ = g.notify(&format!("Posted to {}'s Snapmatic! ({likes} likes)", profile.handle()));

        if self.auto_send_partner {
            let partner = profile.partner_contact();
            let _ = self.reactions.schedule(&self.feed, post_id, partner, now_ms);
        }
    }

    /// Toggles Reel recording on/off.
    pub fn toggle_reel(&mut self, g: &Game<'_>) {
        if self.recording.is_some() {
            self.finish_reel(g);
            return;
        }

        let now_ms = g.now_ms();
        let (profile, x, y, z, heading, clock, hour) = self.player_snapshot(g);
        let post_id = self.feed.alloc_id();
        let max_secs = self.reel_max_secs();
        let max_duration_ms = (max_secs as u64) * 1_000;

        let mut reel = ActiveReel {
            post_id,
            profile,
            started_ms: now_ms,
            last_frame_ms: now_ms,
            max_duration_ms,
            frames: Vec::new(),
            clock,
            hour,
            x,
            y,
            z,
            heading,
        };

        self.capture_reel_frame(&mut reel);
        self.recording = Some(reel);

        play_sound(g, true);
        let _ = g.help_text(&format!("Snapmatic REC 00:00 (max {max_secs}s)"), 1_200);
    }

    pub fn capture_reel_frame(&self, reel: &mut ActiveReel) {
        if !self.ensure_dirs() {
            return;
        }
        let Some(media_dir) = self.media_dir() else {
            return;
        };
        if let Some(bmp) = capture_bmp(REEL_MAX_WIDTH) {
            let frame_idx = reel.frames.len();
            let fname = format!("reel_{}_{:02}.bmp", reel.post_id, frame_idx);
            let full = join_path(&media_dir, &fname);
            if write_bytes(&full, &bmp) {
                reel.frames.push(format!("media/{fname}"));
            }
        }
    }

    pub fn finish_reel(&mut self, g: &Game<'_>) {
        let Some(reel) = self.recording.take() else {
            return;
        };
        let now_ms = g.now_ms();
        let _ = g.clear_help_text();

        let caption = generate_caption(
            self.caption_style,
            reel.profile,
            PostKind::Reel,
            reel.x,
            reel.y,
            reel.hour,
            reel.post_id,
        );
        let likes = initial_likes(reel.post_id, PostKind::Reel, now_ms);
        let frame_count = reel.frames.len();
        let post = SnapmaticPost {
            id: reel.post_id,
            profile: reel.profile,
            kind: PostKind::Reel,
            media_files: reel.frames,
            caption,
            clock: reel.clock,
            x: reel.x,
            y: reel.y,
            z: reel.z,
            heading: reel.heading,
            likes,
            reactions: Vec::new(),
        };
        let post_id = post.id;
        let profile = post.profile;
        self.feed.add_post(post);
        self.persist_feed_and_gallery();

        play_sound(g, true);
        let _ = g.notify(&format!(
            "Posted Reel ({frame_count}f) to {}'s Snapmatic! ({likes} likes)",
            profile.handle()
        ));

        if self.auto_send_partner {
            let partner = profile.partner_contact();
            let _ = self.reactions.schedule(&self.feed, post_id, partner, now_ms);
        }
    }

    pub fn send_post_to_contact(&mut self, g: &Game<'_>, post_id: u64, contact: &str) {
        let now_ms = g.now_ms();
        match self.reactions.schedule(&self.feed, post_id, contact, now_ms) {
            Some(_) => {
                play_sound(g, true);
                let _ = g.notify(&format!("Sent Snapmatic #{post_id} to {contact}!"));
            }
            None => {
                play_sound(g, false);
                if let Some(post) = self.feed.find_post(post_id) {
                    if post.has_reaction_from(contact) {
                        let _ = g.notify(&format!("{contact} already reacted to #{post_id}."));
                    } else {
                        let _ = g.notify(&format!("Already sent #{post_id} to {contact}."));
                    }
                } else {
                    let _ = g.notify("No Snapmatic post selected.");
                }
            }
        }
    }

    pub fn delete_post(&mut self, g: &Game<'_>, post_id: u64) -> bool {
        let Some(removed) = self.feed.delete_post(post_id) else {
            return false;
        };
        self.reactions.purge_post(post_id);

        if let Some(dir) = self.snapmatic_dir() {
            for rel in &removed.media_files {
                let win_rel = rel.replace('/', "\\");
                let full = join_path(&dir, &win_rel);
                let _ = delete_path(&full);
            }
        }
        self.persist_feed_and_gallery();
        play_sound(g, true);
        let _ = g.notify(&format!("Deleted Snapmatic #{post_id}."));
        true
    }

    /// Periodic 200ms tick: captures Reel frames & delivers due contact reactions.
    pub fn tick(&mut self, g: &Game<'_>) {
        let now_ms = g.now_ms();

        // 1. Active Reel frame capture & auto-stop at max duration
        let mut should_finish = false;
        if let Some(mut reel) = self.recording.take() {
            let elapsed = now_ms.saturating_sub(reel.started_ms);
            if elapsed >= reel.max_duration_ms {
                self.recording = Some(reel);
                should_finish = true;
            } else {
                if now_ms.saturating_sub(reel.last_frame_ms) >= REEL_FRAME_INTERVAL_MS {
                    reel.last_frame_ms = now_ms;
                    self.capture_reel_frame(&mut reel);
                    let secs = (elapsed / 1_000) as u32;
                    let _ = g.help_text(&format!("Snapmatic REC 00:{secs:02} ({} frames)", reel.frames.len()), 1_200);
                }
                self.recording = Some(reel);
            }
        }
        if should_finish {
            self.finish_reel(g);
        }

        // 2. Deliver due delayed contact reactions
        let delivered = self.reactions.process_due(&mut self.feed, now_ms);
        if !delivered.is_empty() {
            self.persist_feed_and_gallery();
            for rx in delivered {
                play_sound(g, true);
                let _ = g.notify(&rx.toast_text());
            }
        }
    }

    pub fn shutdown(&mut self, g: &Game<'_>) {
        if self.recording.is_some() {
            self.finish_reel(g);
        }
        let _ = g.clear_help_text();
        self.persist_feed_and_gallery();
    }
}
