# Changelog

## v0.3.0

- **Drone-Physics FreeCam:** smooth momentum/inertia flight alongside classic Direct FreeCam, configurable speed multiplier (`0.25x–4.0x`), acceleration, linear/angular damping, Shift turbo (`3x`) & Alt precision crawl (`0.25x`), Dutch roll tilt (`-90°..+90°` with quick `0°` reset), smooth FOV zoom (`15°..110°`), and organic multi-sine Handheld Camera Shake (`Off`, `Subtle`, `Documentary`, `Action`).
- **Entity Follow / Orbit Lock:** lock the camera smoothly onto the player, current vehicle, or nearest ped/vehicle within 30 m with configurable Orbit Look-At / Chase Offset styles, distance, height, side offset, and velocity Look-At Lead.
- **Keyframed Cinematic Dolly Tracks:** drop up to 12 camera keyframes (`position`, `pitch/yaw/roll`, `FOV`, per-segment duration) and play them back along a smooth Catmull-Rom cubic spline with `Linear` / `Smoothstep` / `Ease In-Out` easing, `0.25x–4.0x` playback speed, seamless looping, automatic HUD/minimap hiding during playback, and 3 persistent saved track slots.
- **Menu & Launcher UI:** added `Drone & FreeCam`, `Entity Follow`, and `Cinematic Dolly Tracks` submenus in the in-game menu plus matching Drone & Dolly controls in the VIper Launcher setup page, with clean gameplay camera restoration on exit and unload. All existing Screenshots, Snapmatic, and Clean Frame features remain unchanged.

## v0.2.10

- **Fixed: double presses in mod menus.** With several mods installed, one tap of an arrow key,
  Enter, the D-pad or A / Cross could count twice (moving two rows, or selecting and then closing
  the menu). Built on VIper 08494111, which stops the controller copy that older mods needed from
  being read a second time; one updated mod with a menu fixes it for every mod menu.

## v0.2.9

- **New controller chord: View + D-pad down** (hold it, 600 ms) opens the mod menus, instead of L3 + R3, which also is the game's focus mode. Change it with `pad_menu_chord` under `[viper]` in this mod's settings (for example `"L3+R3"` for the old one), and `pad_menu_hold_ms` for the hold time. Every mod uses the same chord. Arrow keys and controller buttons count once in menus. New: `game_language` under `[viper]` runs the game in any of its 13 languages, Japanese included (VIper 3b3fe10f).

## v0.2.8

- **Controller menus work alongside every other mod**: **L3 + R3** opens the newest mod's "VIper Mods" picker even when older mods are installed, and while any mod menu is open the game gets no controller or menu-key input at all (B no longer punches, D-pad up no longer opens the phone) until you let go of the buttons. Native DualSense under every runtime, LARP included (VIper 707533a1).

## v0.2.7

- **Controller menus**: this mod's menu now works with a controller, a native DualSense included. Press **L3 + R3** to open it (with several mods, pick it in the "VIper Mods" list); the D-pad or left stick moves, A / Cross selects, B / Circle goes back, LB / RB change pages, and L3 + R3 closes it. `[viper] pad_menu = false` in its settings turns this off (VIper aa18256e).

## v0.2.6

- **Fix: no more crash when the menu opens.** The previous release was built on a VIper menu change (text that shrinks to fit) that made the game crash with a "device removed" error whenever this mod's menu opened. The menu is back to the VIper 0.2.24 one; your keys and settings are kept (VIper 8711262f).

## v0.2.5

- Snap Photo's default key is now **X** (0.2.4 put it on Num /, which the Local Music Player mod
  uses to play / pause). If your Snap Photo key is still Num / or Alt+K as an earlier version wrote
  it, it moves to X once, in the same game; a key you set yourself stays. Neither Keyboard and
  Mouse Settings nor another store mod uses X.

## v0.2.4

- Built on VIper framework 9d713180: menu text that is too long now shrinks, then ends in "…".
- New default keys, plain keys that Keyboard and Mouse Settings, the game and other store mods
  don't use: Take Screenshot **Pause** (was Ctrl+F12), Snap Photo **Num /** (was Alt+K), Record
  Reel **Num \*** (was Alt+R), Clean frame **Num .** (was Ctrl+F9). With Keyboard and Mouse
  Settings, Ctrl also made you dive and Alt switched shoulders. Keys still on a default an earlier
  version wrote into the settings file (including its fallbacks Alt+F12 / Ctrl+Shift+F12 and
  Alt+F9 / Ctrl+Shift+F9) move once, in the same game; keys you set yourself stay. The menu and
  the settings page show the new keys.

## v0.2.3

- Screenshots and Snapmatic photos are no longer pure white. The mod copied the game window
  through GDI, which on a flip-model swap chain (the usual way games present now, and what some
  runtimes always use) gives an empty, white surface. It now copies what is on screen at the
  window's place, falls back to PrintWindow and then to the old way, and skips any result that is
  one flat colour. Screenshot Mod and 0.2.0-0.2.2 used the same old copy. The log names the way
  that worked once per session (`photo-screenshot: capturing with ...`).
- Menu titles and rows fit on screen: the main title is "Photo/Screenshot" (no version number),
  "Screenshots" for the settings page, "Auto-Send to Partner" and "Send Post #N".

## v0.2.2

- The new default keys now work in the first game after the update. 0.2.1 moved a key still on
  0.2.0's default (Screenshot F12, Clean frame F9) in the settings file only after the game had
  read it, so that first game kept F12 / F9 and clashed with the menu key the launcher gives
  another mod. Now Screenshot is on Ctrl+F12 and Clean frame on Ctrl+F9 right away. Keys you set
  yourself are still kept.
- Settings page: Reset Defaults no longer makes the one-time key move run again, so keys you
  pick after a reset stay.

## v0.2.1

- New default keys, so no other store mod shares them: Screenshot is now Ctrl+F12 (was F12) and
  Clean frame Ctrl+F9 (was F9). Bare F5-F12 are the keys the launcher gives other mods' menus.
- Keys you set yourself are kept. A key still on the old default (F12 or F9, which 0.2.0 wrote
  into the settings file, also when it came from Screenshot Mod or No DoF & Vignette) moves to the
  new default once; bind it back in Key Bindings or on the settings page if you want it, and
  it stays.

## v0.2.0

Better Snapmatic, Screenshot Mod and No DoF & Vignette are now one mod: **Photo & Screenshot**.

- One menu with three parts, each with its own on/off switch: Screenshots, Snapmatic and Clean
  frame. Turning a part off also turns off its hotkeys.
- Screenshots (from Screenshot Mod): full-resolution PNG or BMP of the game window with a
  timestamped name, saved to a folder you choose. Hotkey `take_screenshot`, default F12.
- Clean frame (from No DoF & Vignette): turns off depth of field, the vignette, or both. It starts
  off. Hotkey `clean_frame`, default F9, now switches it on and off; what it removes is a setting
  (menu row "Clean Frame Removes" or the setup page) instead of a four-step cycle on the key.
- Snapmatic: unchanged features and hotkeys (Alt+K, Alt+R), its posts, Reels and options are kept.
  "Profiles, Sharing & Options" now holds sending, both profiles and the Snapmatic options.
- Launcher setup page: the Screenshot Mod page, extended with the three part switches, the Clean
  frame setting and all hotkeys.
- Settings carry over on first start: Screenshot Mod's folder, format, prefix, sound, toast and
  hotkey, and No DoF & Vignette's settings and hotkey (`toggle` becomes `clean_frame`), wherever
  this mod has no value yet.
- Hotkey changes: none by default. If this mod's own menu key is already F12 or F9, the new hotkey
  takes the first free of Ctrl+F12 / Alt+F12 (screenshots) or Ctrl+F9 / Alt+F9 (Clean frame).
- While the old Screenshot Mod or No DoF & Vignette DLL is still installed, that part stays idle
  here, so one key press doesn't save two screenshots.
- One shared copy of the window capture, image encoders and settings code; files go through the
  framework's file helpers.

## v0.1.0

- First release built from this repository (moved out of the VIper monorepo, where it was
  `mods/examples/better-snapmatic`). Same behaviour as the store's v0.1.0.
