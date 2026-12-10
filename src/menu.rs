//! The one menu: Screenshots, Snapmatic and Clean frame, each with its own on/off switch.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use viper::menu::{Event, Input, Menu, MenuHandler, Page, Row};
use viper::{Game, Result};

use crate::feed::{PostKind, ProfileId, SnapmaticPost, CONTACTS};
use crate::{apply_frame, part_off, play_sound, screenshot, settings, Shared, MOD_VERSION};

// Pages.
const PAGE_MAIN: u32 = 0;
const PAGE_SEND_CONTACT: u32 = 1;
const PAGE_PROFILE_JASON: u32 = 2;
const PAGE_PROFILE_LUCIA: u32 = 3;
const PAGE_POST_DETAIL: u32 = 4;
const PAGE_SHOT_SETTINGS: u32 = 5;
const PAGE_SNAP_MORE: u32 = 6;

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
            format!("Photo & Screenshot v{MOD_VERSION}"),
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
            "Screenshot Settings",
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
                Row::toggle("Auto-Send New Posts to Partner", snap.auto_send_partner)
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
        Page::new(PAGE_SEND_CONTACT, format!("Send Post #{post_id} to Contact"), rows)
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
            _ => return Ok(()),
        }
        refresh(menu, self.main_page(g));
        Ok(())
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
        Ok(self.main_page(g))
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
}
