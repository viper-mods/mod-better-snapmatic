# Photo & Screenshot

One mod for taking pictures in GTA VI, in three parts that can each be switched off:

- **Screenshots**: full-resolution PNG or BMP of the game window, saved with a timestamped name
  to a folder you choose (Pause).
- **Snapmatic**: photos (X) and short Reels (Num *) posted to Jason's or Lucia's profile, sent
  to contacts for reactions, browsed in the menu and in `mods\viper-snapmatic\gallery.html`.
- **Clean frame**: turns off depth of field and/or the vignette (Num .).

Settings are in `mods\viper_better_snapmatic.toml`, edited by the launcher's setup page and Key
Bindings tab; the in-game menu changes them too. This mod replaces Screenshot Mod and No DoF &
Vignette and takes over their settings on first start.

A [VIper](https://github.com/viper-community/viper) mod for GTA VI. Install it from the mod store
in the VIper launcher. (Its store id is still `better-snapmatic`, so existing installs update in
place.)

## Building

```sh
rustup target add x86_64-pc-windows-msvc
cargo build --release --locked
cargo test --lib --target aarch64-apple-darwin   # host tests (use your host's target)
```

The DLL is `target/x86_64-pc-windows-msvc/release/viper_better_snapmatic.dll`.

## Releasing

Bump `version` in `Cargo.toml`, add a `## v<version>` section to `CHANGELOG.md`, and merge the
change into `main` through a pull request. GitHub Actions builds and attests the DLL, and the
VIper marketplace publishes it after its checks. See
[docs/mod-repos.md](https://github.com/viper-community/viper/blob/main/docs/mod-repos.md).

Don't edit `.github/` or `CODEOWNERS`: they come from the VIper template.

## License

GPL-3.0-or-later. See `LICENSE`.

## Credits

- **deidarazika** (`@davii02_`, [Discord](https://discord.com/users/734985859191013510)) — Better Snapmatic request
- **Prince Sora** (`@princesora`, [Discord](https://discord.com/users/160186639761539072)) — Screenshot Mod request
