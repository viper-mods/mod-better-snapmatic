# Changelog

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
