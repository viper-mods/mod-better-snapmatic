//! The one menu: Screenshots, Snapmatic and Clean frame, each with its own on/off switch.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use viper::menu::{Event, Input, Menu, MenuHandler, Page, Row};
use viper::{Game, Result};

use crate::cinematic::{FollowLockKind, DEFAULT_FOV, MAX_FOV, MAX_KEYFRAMES, MAX_ROLL_RAD, MIN_FOV, TRACK_SLOTS};
use crate::feed::{PostKind, ProfileId, SnapmaticPost, CONTACTS};
use crate::{apply_frame, part_off, play_sound, screenshot, settings, Shared};

// Pages.
const PAGE_MAIN: u32 = 0;
const PAGE_SEND_CONTACT: u32 = 1;
const PAGE_PROFILE_JASON: u32 = 2;
const PAGE_PROFILE_LUCIA: u32 = 3;
const PAGE_POST_DETAIL: u32 = 4;
const PAGE_SHOT_SETTINGS: u32 = 5;
const PAGE_SNAP_MORE: u32 = 6;
const PAGE_DRONE: u32 = 7;
const PAGE_FOLLOW: u32 = 8;
const PAGE_DOLLY: u32 = 9;

// Main page rows.
const ROW_SHOTS_ON: usize = 0;
const ROW_SHOT_NOW: usize = 1;
const ROW_SHOT_SETTINGS: usize = 2;
const ROW_SNAP_ON: usize = 3;
const ROW_SNAP_PHOTO: usize = 4;
const ROW_REEL: usize = 5;
const ROW_SNAP_MORE: usize = 6;
const ROW_FRAME_ON: usize = 7;
const ROW_FRAME_MODE: usize = 8;
const ROW_DRONE_MENU: usize = 9;
const ROW_FOLLOW_MENU: usize = 10;
const ROW_DOLLY_MENU: usize = 11;

// Screenshot settings rows.
const ROW_FORMAT: usize = 0;
const ROW_SHUTTER: usize = 1;
const ROW_TOAST: usize = 2;

// Snapmatic page rows.
const ROW_SEND_LATEST: usize = 0;
const ROW_BROWSE_JASON: usize = 1;
const ROW_BROWSE_LUCIA: usize = 2;
const ROW_AUTO_SEND: usize = 3;
const ROW_REEL_LENGTH: usize = 4;
const ROW_CAPTION_STYLE: usize = 5;
const ROW_SAVE_GALLERY: usize = 6;

fn refresh(menu: &mut Menu, page: Page) {
    if let Some(cur) = menu.page_mut() {
        cur.set_rows(page.rows);
    }
}

pub struct PhotoMenu {
    pub app: Shared,
}

impl PhotoMenu {
    fn main_page(&self, g: &Game<'_>) -> Page {
        let st = self.app.borrow();
        let s = &st.settings;
        let snap = &st.snap;

        let shot_detail = if st.legacy_shot {
            String::from("Old mod installed")
        } else {
            format!("{} · {}", st.keys.shot(), s.format.as_str().to_ascii_uppercase())
        };
        let (reel_label, reel_detail) = match &snap.recording {
            Some(rec) => (
                "Stop Reel",
                format!("REC 00:{:02}", g.now_ms().saturating_sub(rec.started_ms) / 1_000),
            ),
            None => ("Record Reel", format!("{} · max {}s", st.keys.reel(), snap.reel_max_secs())),
        };
        let frame_desc = if st.legacy_frame {
            String::from("The old No DoF & Vignette mod is still installed; remove it to use Clean frame here.")
        } else {
            format!(
                "Turns off depth of field and/or the vignette for clean shots. Hotkey: {}.",
                st.keys.frame()
            )
        };

        Page::new(
            PAGE_MAIN,
            "Photo/Screenshot",
            vec![
                Row::toggle("Screenshots", s.screenshots)
                    .detail(st.keys.shot())
                    .description("Full-resolution PNG/BMP screenshots on a hotkey. Off: the hotkey does nothing."),
                Row::action("Take Screenshot")
                    .detail(shot_detail)
                    .description(format!("Saves to {}", screenshot::output_dir(s))),
                Row::submenu("Screenshot Settings")
                    .detail(format!("{} this session", st.shots.count))
                    .description("Image format, shutter sound, toast. Folder and prefix: the launcher's setup page."),
                Row::toggle("Snapmatic", s.snapmatic)
                    .detail(format!("{} posts", snap.feed.posts.len()))
                    .description("Photos and Reels posted to Jason's or Lucia's profile. Off: its hotkeys do nothing."),
                Row::action("Snap & Post Photo")
                    .detail(format!("{} · {}", st.keys.snap(), snap.detect_profile(g).handle()))
                    .description("Capture the screen and post it to the active protagonist's Snapmatic profile."),
                Row::action(reel_label)
                    .detail(reel_detail)
                    .description("Record a short Reel; it is posted when stopped or at its maximum length."),
                Row::submenu("Profiles, Sharing & Options")
                    .description("Send posts to contacts, browse both profiles, and Snapmatic options."),
                Row::toggle("Clean Frame", s.clean_frame)
                    .detail(st.keys.frame())
                    .description(frame_desc),
                Row::action("Clean Frame Removes")
                    .detail(s.frame_mode.label())
                    .description("Cycle: depth of field + vignette, depth of field only, vignette only."),
                Row::submenu("Drone & FreeCam")
                    .detail(if st.cinematic.active {
                        format!("ON · {}", s.cinematic.flight_mode.label())
                    } else {
                        String::from("Off")
                    })
                    .description("Drone momentum FreeCam, Dutch roll tilt (-90..+90 deg), FOV zoom (15..110 deg), and handheld shake."),
                Row::submenu("Entity Follow")
                    .detail(st.cinematic.follow_lock.label())
                    .description("Lock camera orbit onto Player, Current Vehicle, or nearest ped/vehicle within 30m."),
                Row::submenu("Cinematic Dolly Tracks")
                    .detail(if st.cinematic.playing {
                        format!("PLAYING · {} kfs", st.cinematic.track.keyframes.len())
                    } else {
                        format!("{}/{} keyframes", st.cinematic.track.keyframes.len(), MAX_KEYFRAMES)
                    })
                    .description("Drop up to 12 keyframes, play smooth Catmull-Rom spline tracks, and save/load 3 track slots."),
            ],
        )
    }

    fn drone_page(&self) -> Page {
        let st = self.app.borrow();
        let c = &st.settings.cinematic;
        let roll_deg = (st.cinematic.rig.rotation.roll * (180.0 / core::f32::consts::PI)) as i32;
        let fov_deg = st.cinematic.rig.fov as i32;
        Page::new(
            PAGE_DRONE,
            "Drone & FreeCam",
            vec![
                Row::toggle("FreeCam Active", st.cinematic.active)
                    .detail(if st.cinematic.active { "Active" } else { "Gameplay Cam" })
                    .description("WASD move, Space/Ctrl up/down, Arrows look, Q/E roll, Z/C FOV, Shift turbo, Alt crawl, K keyframe, P play."),
                Row::action("Flight Mode")
                    .detail(c.flight_mode.label())
                    .description("Switch between smooth Drone momentum/inertia flight and Direct instant FreeCam."),
                Row::action("Flight Speed")
                    .detail(format!("{:.2}x", c.speed_mult))
                    .description("Base speed multiplier (0.25x - 4.0x). Hold Shift for 3x Turbo or Alt for 0.25x Precision Crawl."),
                Row::action("Acceleration")
                    .detail(format!("{:.1}", c.accel))
                    .description("Drone thrust responsiveness (higher = snappier acceleration)."),
                Row::action("Linear Damping")
                    .detail(format!("{:.1}", c.linear_damping))
                    .description("How quickly Drone momentum settles to a stop when releasing flight keys."),
                Row::action("Angular Damping")
                    .detail(format!("{:.1}", c.angular_damping))
                    .description("Rotational smoothing for pitch, yaw, roll, and FOV zoom."),
                Row::action("Camera Roll / Dutch Tilt")
                    .detail(format!("{roll_deg} deg"))
                    .description("Step roll tilt (-90..+90 deg). In flight use Q/E to tilt and Backspace to reset."),
                Row::action("Reset Roll to 0 deg")
                    .detail("Level")
                    .description("Snaps camera roll back to 0 degrees immediately."),
                Row::action("Camera FOV")
                    .detail(format!("{fov_deg} deg"))
                    .description("Cycle vertical FOV (15..110 deg). In flight use Z/C for smooth zoom."),
                Row::action("Handheld Shake")
                    .detail(c.shake.label())
                    .description("Organic multi-sine handheld sway: Off, Subtle, Documentary, or Action."),
            ],
        )
    }

    fn follow_page(&self) -> Page {
        let st = self.app.borrow();
        let fc = &st.cinematic.follow_cfg;
        Page::new(
            PAGE_FOLLOW,
            "Entity Follow",
            vec![
                Row::action("Lock onto Player")
                    .detail(if st.cinematic.follow_lock == FollowLockKind::Player { "Locked" } else { "Lock" })
                    .description("Smoothly track Jason or Lucia while keeping free Dutch roll and FOV control."),
                Row::action("Lock onto Current Vehicle")
                    .detail(if st.cinematic.follow_lock == FollowLockKind::CurrentVehicle { "Locked" } else { "Lock" })
                    .description("Track your current vehicle smoothly — great for rolling car shots and chases."),
                Row::action("Lock onto Nearest Ped / Vehicle (30m)")
                    .detail(if matches!(st.cinematic.follow_lock, FollowLockKind::EntityHandle(_)) { "Locked" } else { "Scan" })
                    .description("Finds and locks onto the closest ped or vehicle within 30m of the camera."),
                Row::action("Unlock Follow")
                    .detail(st.cinematic.follow_lock.label())
                    .description("Releases entity lock and returns to free Drone flight."),
                Row::action("Follow Style")
                    .detail(fc.style.label())
                    .description("Orbit Look-At tracks and frames the moving entity; Chase Offset keeps manual look angle."),
                Row::action("Orbit Distance")
                    .detail(format!("{:.1}m", fc.orbit_distance))
                    .description("Distance behind the locked entity (3m - 25m)."),
                Row::action("Orbit Height")
                    .detail(format!("{:.1}m", fc.orbit_height))
                    .description("Vertical height offset above the locked entity (0m - 12m)."),
                Row::action("Orbit Side Offset")
                    .detail(format!("{:.1}m", fc.orbit_side))
                    .description("Lateral offset left/right for dramatic three-quarter rolling shots (-8m..+8m)."),
                Row::action("Look-At Lead")
                    .detail(format!("{:.1}m", fc.look_lead))
                    .description("Leads the camera aim ahead along the moving entity's velocity (0m - 6m)."),
            ],
        )
    }

    fn dolly_page(&self) -> Page {
        let st = self.app.borrow();
        let c = &st.settings.cinematic;
        let n = st.cinematic.track.keyframes.len();
        let total = st.cinematic.track.total_duration(c.dolly_loop);
        let play_label = if st.cinematic.playing { "Stop Dolly Playback" } else { "Play Dolly Track" };
        let play_detail = if st.cinematic.playing {
            format!("{:.1}s / {:.1}s", st.cinematic.play_time_secs, total)
        } else {
            format!("{n} kfs · {:.1}s", total)
        };
        let slot_detail = |i: usize| -> String {
            match &st.cinematic.saved_slots[i] {
                Some(t) => format!("{} ({} kfs)", t.name, t.keyframes.len()),
                None => String::from("Empty"),
            }
        };
        Page::new(
            PAGE_DOLLY,
            "Cinematic Dolly",
            vec![
                Row::action(play_label)
                    .detail(play_detail)
                    .description("Plays the Catmull-Rom cubic spline through all keyframes (in flight: press P)."),
                Row::action("Drop Keyframe Here")
                    .detail(format!("{n}/{MAX_KEYFRAMES}"))
                    .description("Records current FreeCam position, pitch/yaw/roll, and FOV (in flight: press K)."),
                Row::action("Spline Easing")
                    .detail(c.dolly_easing.label())
                    .description("Cycle easing curve: Linear, Smoothstep, or Ease In-Out."),
                Row::action("Playback Speed")
                    .detail(format!("{:.2}x", c.dolly_speed))
                    .description("Cycle dolly playback speed multiplier (0.25x - 4.0x)."),
                Row::toggle("Loop Playback", c.dolly_loop)
                    .description("Seamlessly loops back from the last keyframe to the first."),
                Row::toggle("Auto-Hide HUD During Playback", c.dolly_hide_hud)
                    .description("Automatically hides HUD/minimap during dolly playback and restores it on stop."),
                Row::action("Segment Duration")
                    .detail(format!("{:.1}s", c.default_segment_secs))
                    .description("Default seconds per keyframe segment (1s / 2s / 3s / 5s / 8s)."),
                Row::action("Remove Last Keyframe")
                    .detail(if n > 0 { format!("Remove #{n}") } else { String::from("Empty") })
                    .description("Removes the most recently dropped keyframe."),
                Row::action("Clear All Keyframes")
                    .detail(format!("{n} kfs"))
                    .description("Clears the active dolly track."),
                Row::action("Save / Load Slot 1")
                    .detail(slot_detail(0))
                    .description("Saves active track to Slot 1 (if active has keyframes), or loads Slot 1 if active is empty."),
                Row::action("Save / Load Slot 2")
                    .detail(slot_detail(1))
                    .description("Saves active track to Slot 2 (if active has keyframes), or loads Slot 2 if active is empty."),
                Row::action("Save / Load Slot 3")
                    .detail(slot_detail(2))
                    .description("Saves active track to Slot 3 (if active has keyframes), or loads Slot 3 if active is empty."),
            ],
        )
    }

    fn shot_settings_page(&self) -> Page {
        let st = self.app.borrow();
        let s = &st.settings;
        let dir = screenshot::output_dir(s);
        let last = match (&st.shots.last_name, st.shots.last_size) {
            (Some(n), Some((w, h))) => format!("Last saved: {n} ({w}x{h})"),
            (Some(n), None) => format!("Last saved: {n}"),
            _ => format!("Press {} to take a screenshot.", st.keys.shot()),
        };
        Page::new(
            PAGE_SHOT_SETTINGS,
            "Screenshots",
            vec![
                Row::action("Image Format")
                    .detail(s.format.label())
                    .description("Switch between lossless PNG and uncompressed 24-bit BMP."),
                Row::toggle("Shutter Sound", s.shutter_sound).description("Play a confirmation sound when a screenshot is saved."),
                Row::toggle("Saved Toast", s.toast_notifications).description("Show the saved file name and resolution on screen."),
                Row::action("Destination Folder")
                    .detail(dir.rsplit('\\').next().filter(|l| !l.is_empty()).unwrap_or(&dir))
                    .description(format!("{dir} (change it on the launcher's setup page)")),
                Row::action("Filename Prefix").detail(&s.prefix).description(format!(
                    "Example: {} (change it on the launcher's setup page)",
                    screenshot::file_name(&s.prefix, &Default::default(), 1, s.format.as_str())
                )),
                Row::action("This Session").detail(format!("{}", st.shots.count)).description(last),
            ],
        )
    }

    fn snap_more_page(&self) -> Page {
        let st = self.app.borrow();
        let snap = &st.snap;
        let latest = snap
            .feed
            .latest_post()
            .map(|p| format!("#{} {}", p.id, p.kind.label()))
            .unwrap_or_else(|| String::from("None"));
        Page::new(
            PAGE_SNAP_MORE,
            "Snapmatic",
            vec![
                Row::submenu("Send Latest Post to Contact")
                    .detail(latest)
                    .description("Send your latest photo or Reel to a contact for a delayed <3 reaction."),
                Row::submenu("Browse @jason_duval")
                    .detail(format!("{} posts", snap.feed.stats_for_profile(ProfileId::Jason).total_posts()))
                    .description("Jason's photos, Reels, likes and reactions."),
                Row::submenu("Browse @lucia_caminos")
                    .detail(format!("{} posts", snap.feed.stats_for_profile(ProfileId::Lucia).total_posts()))
                    .description("Lucia's photos, Reels, likes and reactions."),
                Row::toggle("Auto-Send to Partner", snap.auto_send_partner)
                    .description("Send every new post or Reel to Lucia/Jason automatically."),
                Row::action("Reel Max Length")
                    .detail(format!("{}s", snap.reel_max_secs()))
                    .description("Cycle 4s / 6s / 10s."),
                Row::action("Caption Style")
                    .detail(snap.caption_style.label())
                    .description("Cycle: Auto Location / Vice Vibes / Bonnie & Clyde / Minimal."),
                Row::toggle("Save Gallery HTML", snap.save_gallery_html)
                    .description("Keep mods\\viper-snapmatic\\gallery.html updated to view photos and Reels in a browser."),
            ],
        )
    }

    fn send_contact_page(&self) -> Page {
        let st = self.app.borrow();
        let snap = &st.snap;
        let target = snap.selected_post_id.or_else(|| snap.feed.latest_post().map(|p| p.id));
        let Some(post_id) = target.filter(|&id| snap.feed.find_post(id).is_some()) else {
            return Page::new(
                PAGE_SEND_CONTACT,
                "Send to Contact",
                vec![Row::action("No Snapmatic posts yet").description(format!(
                    "Press {} to snap a photo or {} to record a Reel first.",
                    st.keys.snap(),
                    st.keys.reel()
                ))],
            );
        };
        let post = snap.feed.find_post(post_id);
        let rows = CONTACTS
            .iter()
            .map(|&contact| {
                let reacted = post.is_some_and(|p| p.has_reaction_from(contact));
                let pending = snap
                    .reactions
                    .pending
                    .iter()
                    .any(|r| r.post_id == post_id && r.contact.eq_ignore_ascii_case(contact));
                let detail = if reacted {
                    "Reacted <3"
                } else if pending {
                    "Sending..."
                } else {
                    "Send"
                };
                Row::action(contact)
                    .detail(detail)
                    .description(format!("Send Snapmatic #{post_id} to {contact}."))
            })
            .collect();
        Page::new(PAGE_SEND_CONTACT, format!("Send Post #{post_id}"), rows)
    }

    fn profile_page(&self, profile: ProfileId) -> Page {
        let mut st = self.app.borrow_mut();
        let keys = format!("{} or {}", st.keys.snap(), st.keys.reel());
        let snap = &mut st.snap;
        snap.active_profile_page = profile;
        let stats = snap.feed.stats_for_profile(profile);
        let posts: Vec<SnapmaticPost> = snap.feed.posts_for_profile(profile).into_iter().cloned().collect();
        snap.profile_list_ids = posts.iter().map(|p| p.id).collect();

        let mut rows = Vec::with_capacity(posts.len() + 2);
        rows.push(
            Row::action(format!(
                "{} | {}P {}R | {} Likes",
                profile.handle(),
                stats.photo_count,
                stats.reel_count,
                stats.total_likes
            ))
            .detail(format!("{} <3", stats.total_reactions))
            .description(profile.bio()),
        );
        if posts.is_empty() {
            rows.push(
                Row::action("No posts on this profile yet").description(format!("Play as this protagonist and press {keys} to post.")),
            );
        }
        for p in &posts {
            let tag = match p.kind {
                PostKind::Photo => "Photo",
                PostKind::Reel => "Reel",
            };
            let detail = if p.reactions.is_empty() {
                format!("{} | {} likes", p.clock, p.likes)
            } else {
                format!("{} | {}L {}<3", p.clock, p.likes, p.reactions.len())
            };
            rows.push(
                Row::submenu(format!("[{tag}] {}", p.caption))
                    .detail(detail)
                    .description(format!("Reactions: {}", p.reactions_summary())),
            );
        }
        let id = if profile == ProfileId::Lucia {
            PAGE_PROFILE_LUCIA
        } else {
            PAGE_PROFILE_JASON
        };
        Page::new(id, format!("{}'s Profile", profile.handle()), rows)
    }

    fn post_detail_page(&self, post_id: u64) -> Page {
        let st = self.app.borrow();
        let Some(post) = st.snap.feed.find_post(post_id) else {
            return Page::new(PAGE_POST_DETAIL, "Post Not Found", vec![Row::action("This post was deleted.")]);
        };
        let media = if post.media_files.is_empty() {
            String::from("Metadata only")
        } else if post.kind == PostKind::Reel {
            format!("{} BMP frames", post.media_files.len())
        } else {
            String::from("BMP saved")
        };
        Page::new(
            PAGE_POST_DETAIL,
            format!("{} #{}", post.kind.label(), post.id),
            vec![
                Row::action(post.caption.clone())
                    .detail(format!("{} | {} likes", post.clock, post.likes))
                    .description(format!(
                        "{} | {} | Reactions: {}",
                        post.profile.handle(),
                        media,
                        post.reactions_summary()
                    )),
                Row::submenu("Send to Contact")
                    .detail(format!("{} <3", post.reactions.len()))
                    .description("Send this post to Lucia, Jason, or another contact."),
                Row::action("Delete Post")
                    .detail("Remove")
                    .description("Delete this post and its saved BMP file(s)."),
            ],
        )
    }

    /// Saves the settings file after a change from the menu.
    fn saved(&self, g: &Game<'_>) {
        settings::persist(&self.app.borrow().settings);
        play_sound(g, true);
    }

    fn main_event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) -> Result<()> {
        match ev {
            Event::Toggled { row: ROW_SHOTS_ON, on, .. } => {
                self.app.borrow_mut().settings.screenshots = on;
                self.saved(g);
            }
            Event::Selected { row: ROW_SHOT_NOW, .. } => {
                let mut st = self.app.borrow_mut();
                if st.settings.screenshots {
                    st.take_screenshot(g);
                } else {
                    part_off(g, "Screenshots");
                }
            }
            Event::Selected {
                row: ROW_SHOT_SETTINGS, ..
            } => {
                menu.push(self.shot_settings_page());
                return Ok(());
            }
            Event::Toggled { row: ROW_SNAP_ON, on, .. } => {
                self.app.borrow_mut().set_snapmatic(g, on);
                self.saved(g);
            }
            Event::Selected { row: ROW_SNAP_PHOTO, .. } => {
                let mut st = self.app.borrow_mut();
                if st.settings.snapmatic {
                    st.snap.snap_photo(g);
                } else {
                    part_off(g, "Snapmatic");
                }
            }
            Event::Selected { row: ROW_REEL, .. } => {
                let mut st = self.app.borrow_mut();
                if st.settings.snapmatic {
                    st.snap.toggle_reel(g);
                } else {
                    part_off(g, "Snapmatic");
                }
            }
            Event::Selected { row: ROW_SNAP_MORE, .. } => {
                menu.push(self.snap_more_page());
                return Ok(());
            }
            Event::Toggled { row: ROW_FRAME_ON, on, .. } => {
                self.app.borrow_mut().settings.clean_frame = on;
                apply_frame(&self.app, g);
                self.saved(g);
            }
            Event::Selected { row: ROW_FRAME_MODE, .. } => {
                {
                    let mut st = self.app.borrow_mut();
                    st.settings.frame_mode = st.settings.frame_mode.next();
                }
                apply_frame(&self.app, g);
                self.saved(g);
            }
            Event::Selected { row: ROW_DRONE_MENU, .. } => {
                menu.push(self.drone_page());
                return Ok(());
            }
            Event::Selected { row: ROW_FOLLOW_MENU, .. } => {
                menu.push(self.follow_page());
                return Ok(());
            }
            Event::Selected { row: ROW_DOLLY_MENU, .. } => {
                menu.push(self.dolly_page());
                return Ok(());
            }
            _ => return Ok(()),
        }
        refresh(menu, self.main_page(g));
        Ok(())
    }

    fn drone_event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) {
        let mut persist = false;
        match ev {
            Event::Toggled { row: 0, on, .. } => {
                let mut st = self.app.borrow_mut();
                if on {
                    if let Err(e) = st.cinematic.enter_freecam(g) {
                        play_sound(g, false);
                        let _ = g.notify(&format!("Drone FreeCam: {e}"));
                    } else {
                        play_sound(g, true);
                    }
                } else {
                    st.cinematic.exit_freecam(g, 250);
                    play_sound(g, true);
                }
            }
            Event::Selected { row, .. } => {
                let mut st = self.app.borrow_mut();
                let c = &mut st.settings.cinematic;
                match row {
                    1 => {
                        c.flight_mode = c.flight_mode.toggle();
                        persist = true;
                    }
                    2 => {
                        c.speed_mult = match (c.speed_mult * 100.0) as i32 {
                            0..=35 => 0.5,
                            36..=75 => 1.0,
                            76..=125 => 1.5,
                            126..=175 => 2.0,
                            176..=250 => 3.0,
                            251..=350 => 4.0,
                            _ => 0.25,
                        };
                        persist = true;
                    }
                    3 => {
                        c.accel = if c.accel >= 18.0 { 2.0 } else { c.accel + 2.0 };
                        persist = true;
                    }
                    4 => {
                        c.linear_damping = if c.linear_damping >= 11.0 { 1.0 } else { c.linear_damping + 1.5 };
                        persist = true;
                    }
                    5 => {
                        c.angular_damping = if c.angular_damping >= 14.0 { 2.0 } else { c.angular_damping + 2.0 };
                        persist = true;
                    }
                    6 => {
                        let step = 15.0_f32 * (core::f32::consts::PI / 180.0);
                        let next = st.cinematic.rig.rotation.roll + step;
                        st.cinematic.rig.rotation.roll = if next > MAX_ROLL_RAD + 0.01 { -MAX_ROLL_RAD } else { next };
                        play_sound(g, true);
                    }
                    7 => {
                        st.cinematic.rig.rotation.roll = 0.0;
                        st.cinematic.rig.ang_velocity.roll = 0.0;
                        play_sound(g, true);
                    }
                    8 => {
                        let next = st.cinematic.rig.fov + 10.0;
                        st.cinematic.rig.fov = if next > MAX_FOV { MIN_FOV } else { next.clamp(MIN_FOV, MAX_FOV) };
                        play_sound(g, true);
                    }
                    9 => {
                        c.shake = c.shake.next();
                        persist = true;
                    }
                    _ => return,
                }
            }
            _ => return,
        }
        if persist {
            self.saved(g);
        }
        refresh(menu, self.drone_page());
    }

    fn follow_event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) {
        let Event::Selected { row, .. } = ev else { return };
        {
            let mut st = self.app.borrow_mut();
            match row {
                0 => {
                    if st.cinematic.enter_freecam(g).is_ok() {
                        st.cinematic.stop_dolly(g);
                        st.cinematic.follow_lock = FollowLockKind::Player;
                        play_sound(g, true);
                    } else {
                        play_sound(g, false);
                    }
                }
                1 => {
                    let in_veh = g.player().is_ok_and(|p| p.vehicle().ok().flatten().is_some());
                    if in_veh && st.cinematic.enter_freecam(g).is_ok() {
                        st.cinematic.stop_dolly(g);
                        st.cinematic.follow_lock = FollowLockKind::CurrentVehicle;
                        play_sound(g, true);
                    } else {
                        play_sound(g, false);
                        let _ = g.notify("Enter a vehicle first to lock onto Current Vehicle.");
                    }
                }
                2 => match st.cinematic.lock_nearest_entity(g) {
                    Ok(kind) => {
                        play_sound(g, true);
                        let _ = g.notify(&format!("Entity Follow locked onto nearest {kind}."));
                    }
                    Err(_) => {
                        play_sound(g, false);
                        let _ = g.notify("No ped or vehicle found within 30m.");
                    }
                },
                3 => {
                    st.cinematic.follow_lock = FollowLockKind::None;
                    play_sound(g, true);
                }
                4 => {
                    st.cinematic.follow_cfg.style = st.cinematic.follow_cfg.style.toggle();
                    play_sound(g, true);
                }
                5 => {
                    let d = st.cinematic.follow_cfg.orbit_distance;
                    st.cinematic.follow_cfg.orbit_distance = if d >= 24.0 { 3.5 } else { d + 3.0 };
                    play_sound(g, true);
                }
                6 => {
                    let h = st.cinematic.follow_cfg.orbit_height;
                    st.cinematic.follow_cfg.orbit_height = if h >= 11.0 { 0.5 } else { h + 1.5 };
                    play_sound(g, true);
                }
                7 => {
                    let s = st.cinematic.follow_cfg.orbit_side;
                    st.cinematic.follow_cfg.orbit_side = if s >= 8.0 { -8.0 } else { s + 2.0 };
                    play_sound(g, true);
                }
                8 => {
                    let l = st.cinematic.follow_cfg.look_lead;
                    st.cinematic.follow_cfg.look_lead = if l >= 6.0 { 0.0 } else { l + 1.5 };
                    play_sound(g, true);
                }
                _ => return,
            }
        }
        refresh(menu, self.follow_page());
    }

    fn dolly_event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) {
        let mut persist = false;
        match ev {
            Event::Toggled { row, on, .. } => {
                let mut st = self.app.borrow_mut();
                match row {
                    4 => st.settings.cinematic.dolly_loop = on,
                    5 => st.settings.cinematic.dolly_hide_hud = on,
                    _ => return,
                }
                persist = true;
            }
            Event::Selected { row, .. } => {
                let mut st = self.app.borrow_mut();
                match row {
                    0 => {
                        if st.cinematic.playing {
                            st.cinematic.stop_dolly(g);
                            play_sound(g, true);
                        } else {
                            let cfg = st.settings.cinematic.clone();
                            match st.cinematic.start_dolly(g, &cfg) {
                                Ok(()) => {
                                    play_sound(g, true);
                                    drop(st);
                                    menu.close();
                                    return;
                                }
                                Err(e) => {
                                    play_sound(g, false);
                                    let _ = g.notify(&format!("Dolly: {e}"));
                                }
                            }
                        }
                    }
                    1 => {
                        let dur = st.settings.cinematic.default_segment_secs;
                        match st.cinematic.drop_keyframe(g, dur) {
                            Ok(n) => {
                                play_sound(g, true);
                                let _ = g.notify(&format!("Dropped keyframe #{n}/{MAX_KEYFRAMES}"));
                            }
                            Err(e) => {
                                play_sound(g, false);
                                let _ = g.notify(&format!("Dolly: {e}"));
                            }
                        }
                    }
                    2 => {
                        st.settings.cinematic.dolly_easing = st.settings.cinematic.dolly_easing.next();
                        persist = true;
                    }
                    3 => {
                        let sp = st.settings.cinematic.dolly_speed;
                        st.settings.cinematic.dolly_speed = match (sp * 100.0) as i32 {
                            0..=35 => 0.5,
                            36..=65 => 0.75,
                            66..=90 => 1.0,
                            91..=125 => 1.5,
                            126..=175 => 2.0,
                            176..=250 => 3.0,
                            251..=350 => 4.0,
                            _ => 0.25,
                        };
                        persist = true;
                    }
                    6 => {
                        let d = st.settings.cinematic.default_segment_secs;
                        st.settings.cinematic.default_segment_secs = match d as i32 {
                            0..=1 => 2.0,
                            2 => 3.0,
                            3..=4 => 5.0,
                            5..=7 => 8.0,
                            _ => 1.0,
                        };
                        persist = true;
                    }
                    7 => {
                        if st.cinematic.track.pop().is_some() {
                            play_sound(g, true);
                        } else {
                            play_sound(g, false);
                        }
                    }
                    8 => {
                        st.cinematic.stop_dolly(g);
                        st.cinematic.track.clear();
                        st.cinematic.rig.fov = DEFAULT_FOV;
                        play_sound(g, true);
                        let _ = g.notify("Cleared active dolly track");
                    }
                    9..=11 => {
                        let slot = row - 9;
                        if slot < TRACK_SLOTS {
                            if !st.cinematic.track.keyframes.is_empty() {
                                if st.cinematic.save_slot(g, slot) {
                                    play_sound(g, true);
                                    let _ = g.notify(&format!("Saved dolly track to Slot {}", slot + 1));
                                }
                            } else if st.cinematic.load_slot(slot) {
                                play_sound(g, true);
                                let _ = g.notify(&format!("Loaded dolly track from Slot {}", slot + 1));
                            } else {
                                play_sound(g, false);
                                let _ = g.notify(&format!("Slot {} is empty (drop keyframes first to save).", slot + 1));
                            }
                        }
                    }
                    _ => return,
                }
            }
            _ => return,
        }
        if persist {
            self.saved(g);
        }
        refresh(menu, self.dolly_page());
    }

    fn shot_settings_event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) {
        {
            let mut st = self.app.borrow_mut();
            let s = &mut st.settings;
            match ev {
                Event::Selected { row: ROW_FORMAT, .. } => s.format = s.format.toggle(),
                Event::Toggled { row: ROW_SHUTTER, on, .. } => s.shutter_sound = on,
                Event::Toggled { row: ROW_TOAST, on, .. } => s.toast_notifications = on,
                _ => return,
            }
        }
        self.saved(g);
        refresh(menu, self.shot_settings_page());
    }

    fn snap_more_event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) {
        match ev {
            Event::Selected { row: ROW_SEND_LATEST, .. } => {
                {
                    let mut st = self.app.borrow_mut();
                    st.snap.selected_post_id = st.snap.feed.latest_post().map(|p| p.id);
                }
                menu.push(self.send_contact_page());
                return;
            }
            Event::Selected { row: ROW_BROWSE_JASON, .. } => {
                menu.push(self.profile_page(ProfileId::Jason));
                return;
            }
            Event::Selected { row: ROW_BROWSE_LUCIA, .. } => {
                menu.push(self.profile_page(ProfileId::Lucia));
                return;
            }
            Event::Toggled {
                row: ROW_AUTO_SEND, on, ..
            } => self.app.borrow_mut().snap.auto_send_partner = on,
            Event::Selected { row: ROW_REEL_LENGTH, .. } => self.app.borrow_mut().snap.cycle_reel_duration(),
            Event::Selected {
                row: ROW_CAPTION_STYLE, ..
            } => {
                let mut st = self.app.borrow_mut();
                st.snap.caption_style = st.snap.caption_style.next();
            }
            Event::Toggled {
                row: ROW_SAVE_GALLERY, on, ..
            } => {
                let mut st = self.app.borrow_mut();
                st.snap.save_gallery_html = on;
                if on {
                    st.snap.persist_feed_and_gallery();
                }
            }
            _ => return,
        }
        self.app.borrow().snap.save_store(g);
        play_sound(g, true);
        refresh(menu, self.snap_more_page());
    }
}

impl MenuHandler for PhotoMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        self.app.borrow_mut().menu_open = true;
        Ok(self.main_page(g))
    }

    fn closed(&mut self, _g: &Game<'_>) {
        self.app.borrow_mut().menu_open = false;
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        let page = match event {
            Event::Selected { page, .. } | Event::Toggled { page, .. } => page,
            _ => return Ok(()),
        };
        match (page, event) {
            (PAGE_MAIN, ev) => self.main_event(g, menu, ev)?,
            (PAGE_SHOT_SETTINGS, ev) => self.shot_settings_event(g, menu, ev),
            (PAGE_SNAP_MORE, ev) => self.snap_more_event(g, menu, ev),
            (PAGE_DRONE, ev) => self.drone_event(g, menu, ev),
            (PAGE_FOLLOW, ev) => self.follow_event(g, menu, ev),
            (PAGE_DOLLY, ev) => self.dolly_event(g, menu, ev),

            (PAGE_SEND_CONTACT, Event::Selected { row, .. }) => {
                let target = {
                    let st = self.app.borrow();
                    st.snap.selected_post_id.or_else(|| st.snap.feed.latest_post().map(|p| p.id))
                };
                if let (Some(post_id), Some(&contact)) = (target, CONTACTS.get(row)) {
                    self.app.borrow_mut().snap.send_post_to_contact(g, post_id, contact);
                    refresh(menu, self.send_contact_page());
                } else {
                    play_sound(g, false);
                }
            }

            (PAGE_PROFILE_JASON | PAGE_PROFILE_LUCIA, Event::Selected { row: 0, .. }) => {
                let st = self.app.borrow();
                let profile = st.snap.active_profile_page;
                let stats = st.snap.feed.stats_for_profile(profile);
                play_sound(g, true);
                let _ = g.notify(&format!(
                    "{}: {} photos, {} reels, {} likes",
                    profile.handle(),
                    stats.photo_count,
                    stats.reel_count,
                    stats.total_likes
                ));
            }
            (PAGE_PROFILE_JASON | PAGE_PROFILE_LUCIA, Event::Selected { row, .. }) => {
                let id = self.app.borrow().snap.profile_list_ids.get(row - 1).copied();
                match id {
                    Some(id) => {
                        self.app.borrow_mut().snap.selected_post_id = Some(id);
                        menu.push(self.post_detail_page(id));
                    }
                    None => play_sound(g, false),
                }
            }

            (PAGE_POST_DETAIL, Event::Selected { row: 1, .. }) => menu.push(self.send_contact_page()),
            (PAGE_POST_DETAIL, Event::Selected { row: 2, .. }) => {
                let selected = self.app.borrow().snap.selected_post_id;
                if let Some(id) = selected {
                    let profile = {
                        let mut st = self.app.borrow_mut();
                        st.snap.delete_post(g, id);
                        st.snap.selected_post_id = None;
                        st.snap.active_profile_page
                    };
                    let _ = menu.input(Input::Back);
                    refresh(menu, self.profile_page(profile));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        if let Some(cur) = menu.page() {
            match cur.id {
                PAGE_MAIN => refresh(menu, self.main_page(g)),
                PAGE_DRONE => refresh(menu, self.drone_page()),
                PAGE_FOLLOW => refresh(menu, self.follow_page()),
                PAGE_DOLLY => refresh(menu, self.dolly_page()),
                _ => {}
            }
        }
    }
}
