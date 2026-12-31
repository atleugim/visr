<p align="center">
  <img src="packaging/macos/dock.png" width="128" alt="Visr's icon, a knight's helmet with glowing eyes">
</p>

<h1 align="center">Visr</h1>

<p align="center">
  A native desktop app for the terminals and coding agents that herdr-core runs.
</p>

<p align="center">
  <a href="https://github.com/atleugim/visr/releases/latest"><img src="https://img.shields.io/github/v/release/atleugim/visr" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-lightgrey" alt="Platforms: macOS and Windows">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#contributing">Contributing</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <img src="docs/screenshot.png" width="900" alt="Visr with a folder of agents in the sidebar, two of them side by side, one asking a question, and the changed files of their project on the right">
</p>

Visr is for people who keep many terminals open at once, often with a coding agent in each. It lays
them out in tabs, splits and folders, and shows at a glance which ones are working, which are done
and which need you.

The terminals belong to [herdr-core](https://herdr.dev), not to Visr. herdr-core starts the
programs, keeps their output and history, and reports their status. Visr is the window onto them, so
quitting the app doesn't stop what is running. Closing a pane or a tab does end its terminals, and
Visr asks first when a program is running in the foreground of one.

Visr is written in Rust with [GPUI](https://github.com/zed-industries/gpui), the GPU-accelerated UI
framework from the creators of Zed.

> [!NOTE]
> Visr is before 1.0. Settings and the theme format can still change between minor versions. The
> [changelog](CHANGELOG.md) marks every breaking change.

## Features

### Terminals

- **Tabs, splits and folders.** Put terminals side by side, zoom into one, and group them into
  folders you can collapse and reorder. The layout is saved in herdr-core.
- **Status at a glance.** The sidebar shows which terminals are working, done or blocked, and a
  collapsed folder counts the blocked ones inside it.
- **The editing keys you expect.** Delete by word with `Alt+Backspace` and, on macOS, move by word
  or line with Option or Cmd and the arrows. Drop files on a terminal, from the side panel or from
  another app, to type their paths.
- **Open a folder from the system.** Drop it on Visr's icon to start a terminal in it. On macOS, Open
  With in Finder does the same.

### Agents

- **A graph of your sessions.** See a folder's agents and the subagents they start, what each one is
  doing, and open any of them from there. Pan, zoom and arrange the cards as you like.
- **Agents and models by name.** Visr recognizes Claude Code, Codex, Copilot, Cursor, Gemini,
  OpenCode and Pi, and shows the model in use when it can tell.
- **Notices when it matters.** Visr tells you when a session needs you or is done while you look at
  something else, with a sound if you want one.

### Your project

- **Files and changes.** A side panel shows the files of the active terminal's folder in one tab and
  its git changes in the other. A click on a Markdown file opens it to read, formatted, in place of
  the terminals.
- **The instructions of your agents.** Read the `AGENTS.md` or `CLAUDE.md` of your project without
  leaving Visr, from the More menu or with a shortcut.
- **Your editor.** Open that folder in Zed, VS Code, Cursor, Windsurf, VSCodium or Sublime Text,
  and pick which one in Settings.

### Your setup

- **Themes.** Twelve built in, among them Catppuccin, Dracula, Gruvbox, Nord and Tokyo Night. Pick
  one for dark and one for light, change their colors, or [write your own](docs/themes.md).
- **Fonts and window.** Any installed font for the terminals and for the interface, a wallpaper, or
  a see-through window with blur.
- **Shortcuts.** Search, change or remove any shortcut but Quit's from Settings.

## Install

On macOS, with [Homebrew](https://brew.sh):

```sh
brew install --cask atleugim/tap/visr
```

`brew upgrade` updates it. The app isn't notarized by Apple, so the cask removes the quarantine mark
after installing, which skips the check macOS does on the first launch. If you already have Visr in
Applications from the dmg, add `--force` to replace it. Your settings stay.

Or download the latest version from the
[releases page](https://github.com/atleugim/visr/releases/latest):

| Platform                                       | File                              |
| ---------------------------------------------- | --------------------------------- |
| macOS 11 or later, on Apple Silicon and Intel  | `visr-vX.Y.Z-macos-universal.dmg` |
| Windows on x64                                 | `visr-vX.Y.Z-windows-x64.exe`     |
| Windows on Arm                                 | `visr-vX.Y.Z-windows-arm64.exe`   |

`SHA256SUMS` has the checksum of each file, and `visr-vX.Y.Z-licenses.zip` the licenses of Visr and
of the fonts, icons and themes it includes.

The builds are not signed with a developer certificate yet, so each system asks you to confirm the
first time you open a downloaded one:

- **macOS:** open the dmg, drag Visr to Applications and open it. When macOS blocks it, go to System
  Settings → Privacy & Security and choose Open Anyway. On macOS 14 or earlier, you can also
  right-click Visr and choose Open.
- **Windows:** if SmartScreen warns you, choose More info, then Run anyway.

When a newer Visr is out, a dot shows beside Settings, and the Updates section links to what's new.
Update downloads it there, and Restart to update opens the new version while your terminals keep
running. Visr only installs versions signed by its author. If it can't replace itself, as when you
open it from the dmg on macOS or didn't install it with the installer on Windows, the section links to
the new version instead.

### herdr-core

Visr needs herdr-core. If it is missing or out of date when the app opens, Visr offers to install
it. Newer versions are installed from the Updates section of Settings, while your terminals keep
running.

Visr is an independent project. It is not an official herdr app.

## Configuration

Open Settings with `Cmd+,` on macOS or `Ctrl+Shift+,` on Windows. What you change there is saved to
`config.toml`, which you can also edit yourself:

- macOS: `~/.config/visr/config.toml`
- Windows: `%APPDATA%\visr\config.toml`

Changes apply as soon as you save the file, and it only needs what you want to change:

```toml
# Show sessions and their subagents as a graph.
graph_view = true

# Copy the text you select in a terminal, without pressing the copy shortcut. Off by default.
copy_on_select = true

# Look for new versions of Visr and herdr-core when Visr opens and once a day.
check_for_updates = true

# Where new terminals open. Without it, or when the folder is gone, your home folder.
new_terminal_folder = "~/code"

# The code editor that opens folders and files. Without it, the first one Visr finds.
editor = "VS Code"

# Visr follows the system, with one theme for dark and another for light.
[theme]
dark = "tokyo_night"
light = "github_light"

[font]
size = 15

[window]
opacity = 0.9
blur = true

# What Visr tells you about while you look at something else.
[notifications]
needs_you = true
done = true
sound = "chime" # or none, ping, pop, soft, fanfare

[keys]
toggle_sidebar = "ctrl-shift-b"
```

[docs/themes.md](docs/themes.md) covers the themes, the wallpaper, the see-through window and how to
write a theme of your own.

### Shortcuts

These are the ones to start with. The Keyboard section of Settings lists them all.

| Action                          | macOS                   | Windows                    |
| ------------------------------- | ----------------------- | -------------------------- |
| New tab                         | `Cmd+T`                 | `Ctrl+Shift+T`             |
| Split right                     | `Cmd+D`                 | `Ctrl+Shift+D`             |
| Split down                      | `Cmd+Shift+D`           | `Ctrl+Shift+E`             |
| Next or previous pane           | `Cmd+]`, `Cmd+[`        | `Ctrl+Shift+]`, `Ctrl+Shift+[` |
| Zoom the pane                   | `Cmd+Shift+Enter`       | `Ctrl+Shift+Enter`         |
| Show or hide the graph          | `Cmd+G`                 | `Ctrl+Shift+G`             |
| Open the latest notification    | `Cmd+J`                 | `Ctrl+Shift+J`             |
| Go to the notifications         | `Cmd+Shift+J`           | `Ctrl+Shift+I`             |
| Show or hide the files          | `Cmd+Shift+E`           | `Ctrl+Shift+L`             |
| Show or hide the changes        | `Cmd+Shift+G`           | `Ctrl+Shift+S`             |
| Read the project's instructions | `Cmd+Shift+A`           | `Ctrl+Shift+A`             |
| Go to the side panel, or back   | `Cmd+Shift+P`           | `Ctrl+Shift+P`             |
| Open the More menu              | `Cmd+Shift+M`           | `Ctrl+Shift+M`             |
| Open the tab's menu             | `Cmd+Shift+K`           | `Ctrl+Shift+K`             |
| Show or hide the sidebar        | `Cmd+B`                 | `Ctrl+Shift+B`             |
| Bigger, smaller or usual text   | `Cmd` with `+`, `-`, `0` | `Ctrl` with `+`, `-`, `0` |

## Build from source

You need [rustup](https://rustup.rs). The Rust version is pinned in `rust-toolchain.toml`, and
rustup installs it on the first `cargo` call.

```sh
git clone https://github.com/atleugim/visr.git
cd visr
cargo run -p visr
```

`cargo build --release -p visr` leaves the binary in `target/release/visr` (`visr.exe` on Windows).
On macOS, `scripts/bundle-macos.sh` builds `target/release/Visr.app`, and `scripts/dmg-macos.sh`
packs it into a disk image.

### How the code is organized

Visr is a Cargo workspace:

| Crate       | What it holds                                                   |
| ----------- | --------------------------------------------------------------- |
| `app`       | The `visr` binary: window, sidebar, panes, panels and setup     |
| `ui`        | The design system: components, icons, sizes and motion          |
| `theme`     | The theme file format and the built-in themes                   |
| `app-state` | The terminals, the layout and the graph, without any drawing    |
| `config`    | The defaults for each system and the user's `config.toml`       |
| `hc-client` | The connection to herdr-core                                    |
| `hc-proto`  | herdr-core's wire format                                        |
| `term`      | One terminal's screen, keys and mouse, over `alacritty_terminal` |

[AGENTS.md](AGENTS.md) explains how they depend on each other and the rules the code follows.

## Contributing

Bug reports, ideas and pull requests are welcome. Open an
[issue](https://github.com/atleugim/visr/issues) to report a problem or talk through an idea, and
read [CONTRIBUTING.md](CONTRIBUTING.md) before you send a change. Pull requests go to the `dev`
branch.

## Acknowledgments

Visr stands on the work of others:

- [GPUI](https://github.com/zed-industries/gpui), which draws the whole interface.
- [Alacritty](https://github.com/alacritty/alacritty), whose `alacritty_terminal` crate emulates the
  terminals.
- [Kumo](https://github.com/cloudflare/kumo), Cloudflare's design system, which the interface's look
  follows.
- [Solar Linear icons](https://solar-icons.dev/), from the original set by
  [480 Design](https://www.figma.com/community/file/1166831539721848736) under
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See the
  [attribution notice](crates/ui/assets/icons/solar/NOTICE.txt) for the source and licenses.

## License

Visr is free software under the [GNU General Public License](LICENSE), version 3 or any later
version. Contributions are accepted under the same license.
