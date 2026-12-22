<p align="center">
  <img src="packaging/macos/dock.png" width="128" alt="Visr's icon, a helmet visor">
</p>

<h1 align="center">visr</h1>

<p align="center">A native desktop app for the terminals that herdr-core runs.</p>

<p align="center">
  <img src="docs/screenshot.png" width="900" alt="Visr with the terminals in the sidebar, a coding agent in the open one, and the files of its folder on the right">
</p>

Visr does not own the terminals. herdr-core does: it starts the programs, keeps their output and
history, and reports their status (working, blocked, done). Visr is the window onto them. It draws
the terminals, lays them out in tabs and splits, and shows at a glance which ones need a person.
Closing a pane only stops showing a terminal; it keeps running in herdr-core until it ends or is
killed.

Visr is built with Rust and [GPUI](https://github.com/zed-industries/zed), and runs on macOS and
Windows.

## What it does

- **Tabs, splits and folders.** Lay terminals out side by side, zoom into one, and group them into
  folders you can collapse and reorder. The layout is saved in herdr-core.
- **Status at a glance.** The sidebar shows which terminals are working, done or blocked, and a
  collapsed folder counts the blocked ones inside it.
- **Files and changes.** Side panels show the files and the git changes of the active terminal's
  folder, and the toolbar's menu opens that folder in an editor you have installed.
- **Your look.** Built-in themes for dark and light, your own colors, any installed font, a
  wallpaper behind the terminals, or a see-through window.
- **Your keys.** Change or remove any shortcut but Quit's.

## herdr-core

Visr is not an official herdr project. It is an independent app that talks to herdr-core.

herdr-core is required. When the app opens and herdr-core is missing or out of date, Visr offers
to install it. It also looks for a newer herdr-core when it opens, and installs it from Settings
while your terminals keep running.

## Settings

Open Settings with `Cmd+,` on macOS or `Ctrl+Shift+,` on Windows. It changes the theme, the fonts,
the wallpaper, the window and the shortcuts, and saves them to `config.toml`:

- macOS: `~/.config/visr/config.toml`
- Windows: `%APPDATA%\visr\config.toml`

You can also edit the file yourself. Changes apply as soon as you save it, and it only needs what
you want to change:

```toml
[theme]
dark = "tokyo_night"
light = "github_light"

[font]
size = 15

[window]
opacity = 0.9
blur = true
```

Visr follows the system appearance, with one theme for dark and another for light. See
[docs/themes.md](docs/themes.md) for the wallpaper, the see-through window, and how to write your
own theme.

### Shortcuts

The ones to start with. The Keyboard section of Settings lists them all.

| Action                | macOS             | Windows            |
| --------------------- | ----------------- | ------------------ |
| New tab               | `Cmd+T`           | `Ctrl+Shift+T`     |
| Split right           | `Cmd+D`           | `Ctrl+Shift+D`     |
| Split down            | `Cmd+Shift+D`     | `Ctrl+Shift+E`     |
| Zoom the pane         | `Cmd+Shift+Enter` | `Ctrl+Shift+Enter` |
| Next pane             | `Cmd+]`           | `Ctrl+Shift+]`     |
| Show or hide sidebar  | `Cmd+B`           | `Ctrl+Shift+B`     |

## Download

Builds are published on the
[GitHub releases](https://github.com/atleugim/visr/releases) page. Every release has:

- `visr-vX.Y.Z-macos-universal.dmg`, for Apple Silicon and Intel Macs
- `visr-vX.Y.Z-windows-x64.exe` and `visr-vX.Y.Z-windows-arm64.exe`, the Windows installers
- `visr-vX.Y.Z-licenses.zip`, with the licenses of Visr, its fonts, its icons and its themes
- `SHA256SUMS`, with the checksum of each file

### Open it on macOS

The app is signed ad hoc and not notarized, so macOS asks for confirmation the first time. Open the
dmg, drag Visr to Applications, then right-click Visr and choose Open, and confirm in the dialog.
After that it opens normally.

### Open it on Windows

The installers are not signed, so Windows SmartScreen may warn you. To run it
anyway, choose More info, then Run anyway.

## Build

You need [rustup](https://rustup.rs). The Rust version, components and targets are pinned in
`rust-toolchain.toml`, and rustup installs them on the first `cargo` call. You can also run
`rustup toolchain install`, which is what CI does.

```sh
cargo build --release -p visr
```

The binary is `target/release/visr` (`visr.exe` on Windows). To run it straight from the source:

```sh
cargo run -p visr
```

On macOS, `scripts/bundle-macos.sh` builds `target/release/Visr.app`, and `scripts/dmg-macos.sh`
packs it into a disk image.

## Contributing

Bug reports, ideas and pull requests are welcome. Open an
[issue](https://github.com/atleugim/visr/issues) to report a problem or talk through an idea, and
read [CONTRIBUTING.md](CONTRIBUTING.md) before you send a change.

## License

Visr is free software under the [GNU General Public License](LICENSE), version 3 or any later
version. Contributions are accepted under the same license.

The interface uses [Solar Linear icons](https://solar-icons.dev/). The original icons are by
[480 Design](https://www.figma.com/community/file/1166831539721848736) under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See the
[attribution notice](crates/ui/assets/icons/solar/NOTICE.txt) for the upstream source and licenses.
