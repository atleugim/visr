# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- On Windows, shortcuts with Shift and a symbol or number, such as Ctrl+Shift+, for Settings, work
  instead of typing into the terminal
- On Windows, the taskbar and the Start menu show the new version's icon right after an update
- On Windows, closing a PowerShell that waits for a command no longer asks first, except for the
  one from the Microsoft Store, which still asks because what runs in it can't be seen yet

## [0.7.0] - 2026-12-31

### Added

- Folders and tabs can be pinned to the top of the sidebar, in the order you like
- A click on a file in the Changes tab shows what changed in it, side by side
- A shortcut opens the file shown in place of the panes in your editor

### Changed

- The sidebar opens as wide as the right panel, and a drag pulls both edges onto that width
- A new app icon, a knight's helmet, that follows the dark, clear and tinted looks of macOS 26
- The sidebar dot moves while an agent works, beats when it needs you, and morphs between states
- A live session's dot sits where its close button goes and slides aside on hover
- Buttons, rows and menu items ease into their hover color instead of switching at once
- Tooltips fade and slide in
- Copy log says "Copied" for a moment after it copies

### Removed

- The Use home button of the default terminal folder; choosing your home folder does the same

### Fixed

- Clicks and selections in Claude Code land on the line you point at, not one near the top
- A mouse selection takes in a character at either end only past its middle, as in other terminals
- Output that lines up its columns with tabs, such as `brew list`, is drawn straight
- An open folder's buttons sit at the end of its line, and slide aside when its dot shows
- A collapsed folder no longer shows the dot of a row that ended, which its own line shows
- A plain shell's row no longer shows the idle dot that means an agent is there
- The numbered tab shortcuts open the rows in the order the sidebar shows them, after any move
- Typing in a zoomed pane no longer reaches a pane hidden behind it
- Moving to the next or previous pane while zoomed zooms that pane

## [0.6.0] - 2026-12-29

### Added

- Visr says when a newer Visr is out, with a dot beside Settings and a link to what's new in the
  Updates section, where you can also look for one yourself
- Install a new version of Visr from the Updates section: it downloads it, and restarts when you say
  so, while your terminals keep running
- Copy text in a terminal just by selecting it: turn on Copy on select, in the General section of
  Settings, or with `copy_on_select = true`
- Turn off looking for updates with Check for updates automatically, in the Updates section of
  Settings, or with `check_for_updates = false`

### Changed

- Visr looks for a newer herdr-core once a day while it is open, not only when it opens

### Fixed

- Settings opens after installing herdr-core from Visr, without opening Visr again first
- Shift+Enter adds a line in Claude Code, and in other programs that tell it apart from Enter,
  instead of sending the message
- Shortcuts with Ctrl, Shift and a symbol, such as Ctrl+Shift+/, reach the programs that tell them
  apart
- On Windows, pnpm and other programs that use junctions work in the terminals when the installer
  opens Visr. If Visr was already installed, restart Windows once after updating
- A setting changed while Visr rereads `config.toml` no longer goes back to what it was

### Security

- Visr only installs a new version of itself when its author has signed it

## [0.5.1] - 2026-12-29

### Added

- Read Markdown files inside Visr: click one in the Files tab and it opens, with its headings, lists,
  tables and images, in place of the terminals, which keep running
- Read the instructions your project gives its agents (`AGENTS.md`, `CLAUDE.md`) with Project
  instructions in the More menu, or with `Cmd+Shift+A` (`Ctrl+Shift+A` on Windows)
- Drag a file or a folder from Files or Changes to a terminal to type its path
- While files are dragged, the terminal they would land on has its edge lit
- Use the side panel with the keyboard: `Cmd+Shift+P` (`Ctrl+Shift+P` on Windows) goes to it and
  back, the arrows move between files and folders, Enter opens them and Tab reaches Files and Changes

### Changed

- The first row of Files and Changes no longer touches the line under the tabs

### Fixed

- In a see-through window, the graph is as see-through as the terminals
- Clicking in the side panel, or on an empty part of the window, no longer takes the keyboard from the
  terminal

## [0.5.0] - 2026-12-28

### Added

- Drop a folder on the app icon to open a terminal in it; on macOS, also with Open With in Finder
- Pick the code editor that opens folders and files in Settings → General, or with `editor` in
  `config.toml`
- Each code editor shows its logo in Settings and in the More menu, VS Code included
- Settings whose name doesn't say it all have an (i) that explains them
- Install Visr on macOS with Homebrew: `brew install --cask atleugim/tap/visr`

### Changed

- In a see-through window, the sidebar's color goes around the terminals too, so they look like cards
  over a single surface
- The terminals reach down to the same margin on every side: the bar under them is gone. Settings is
  at the foot of the sidebar, Files and Changes are tabs of the side panel, and each pane's header has
  the button that shows the panel and the three dots menu
- Settings has a General section, which has the graph view and the default folder of new
  terminals
- The fonts are in the Appearance section of Settings, next to the themes
- Tooltips have slightly larger text and a clearer edge
- Closing a pane, a tab or a session asks first when a program is still running in it
- Settings has a line between the options of each group, and Updates is a single group
- Settings has larger titles, and a line under its header, over the sidebar's Settings row and under
  the side panel's tabs parts them from what scrolls
- Notices are roomier and easier to read
- The window's opacity stops at 60% and the wallpaper's dim at 60% lighter or darker, so text stays
  readable and the image is always seen; a value past that in `config.toml` uses the limit

### Fixed

- Files and folders dropped on a terminal are no longer ignored when you were just typing
- A folder's + in the sidebar lines up with the other rows' buttons when the folder has no graph
- A setting changed while another one fails to save is saved too, instead of being lost
- The tab you are in stays in front when the terminal of an earlier tab ends
- Changing a shortcut in Settings keeps your other ones when `keys` is written on one line in
  `config.toml`
- Putting a setting back to its default leaves the comment above it in `config.toml` where it was
- A font size or line height of 0 in `config.toml` no longer freezes Visr: it uses the closest valid
  one and tells you
- Holding Shift or another button while letting go of the mouse no longer leaves a program thinking
  the button is still down
- A drag or a text selection that ends outside its pane finishes there, instead of going on when the
  mouse comes back
- Accents stored apart from their letter, as in some macOS file names, show in the terminals
- The wallpaper's `image` in `config.toml` can start with `~`
- Ctrl+/ undoes in programs such as Emacs and the shell instead of typing a slash
- The three dots menu of a pane is always right before its close button, also in a split,
  and offers to zoom the pane when that button doesn't fit

### Security

- Data crafted to nest too deeply can no longer close Visr while it reads it

## [0.4.1] - 2026-12-24

### Added

- Visr tells you when a session needs you or is done, with a card in the window or a system notification when you are in another app; click it to open that session
- Open the latest notification with Cmd+J / Ctrl+Shift+J
- Pick the sound of a notification, or none, in Settings → Notifications
- Choose what Visr tells you about in Settings → Notifications or a `[notifications]` table in `config.toml`
- Use the menus from the keyboard: the arrows or Tab move, Enter picks and Escape closes
- Open the More menu, the active tab's menu, the files and the changes with a shortcut
- Go to the notifications with Cmd+Shift+J / Ctrl+Shift+I, to open or dismiss any of them
- Move through the buttons and links of the setup screen with Tab
- Choose the folder new terminals open in, in Settings → Appearance or with `new_terminal_folder` in
  `config.toml`; it is your home folder until you do

### Changed

- A folder shows its graph button only while an agent runs in it
- A sidebar folder's + button opens its terminal where that folder's terminals are working
- Icon buttons say what they do when you point at them
- The window no longer shows shortcuts in its menus, its tooltips or where no terminal is open; the
  Keyboard section of Settings lists them
- Rows and menu items react while pressed, and the line between two panes shows when you can drag it
- A finished terminal is removed with the same close button as the others, and the number of
  sessions that need you in a closed folder stands out more
- The window shown when herdr-core can't be reached looks like the rest of the app
- The Keyboard section of Settings no longer moves the keyboard to its search when it opens

### Fixed

- A graph card's tooltip no longer stays behind while the card is dragged
- The editor's logo in the toolbar's menu can be seen in light themes

## [0.4.0] - 2026-12-23

### Added

- See a folder's sessions, or a single terminal, with the subagents they start, as a graph that
  shows what each one is doing, and open any of them from there
- A folder's graph starts at the folder, with its agents and their subagents under it; plain shells
  are left out
- Start a terminal in a sidebar folder with its + button
- Make the text of the terminals bigger or smaller with Cmd and +, - or 0 on macOS, and Ctrl elsewhere; it lasts until Visr quits
- Drop files on a terminal to type their paths; Visr says when it leaves one out because its name isn't safe in a shell
- Open or close the graph with Cmd+G / Ctrl+Shift+G
- Drag the graph's background or scroll to move around it, and drag a session's card to place it
- Graph cards show a model when it can be identified, and a status icon that turns while the
  agent works
- Turn the graph off in Settings → Appearance or with `graph_view = false` in `config.toml`, which
  lists subagents in the sidebar again
- Zoom the graph with a pinch, Cmd+scroll / Ctrl+scroll, the + and - keys or its buttons, and fit
  it to the window with 0
- Graph cards grow to show a session's full name, up to a limit, and a card's right edge can be
  dragged to widen it further, or double-clicked to reset it
- Make the window see-through with a background opacity and an optional blur, from Settings or a `[window]` table in `config.toml`; the sidebar stays more opaque than the terminals in a see-through window
- Check for a newer herdr-core and install it from the new Updates section in Settings; your terminals keep running through the update
- See Visr's own version in the Updates section of Settings, with a link to its releases
- Put a whole section of Settings (Appearance, Font or Keyboard) back to its defaults with Reset; Visr asks first
- See every shortcut and its default in the new Keyboard section of Settings, search them, change one by pressing the new keys or remove it with Backspace; Visr asks before taking a shortcut another action uses
- Pick the terminal font's family and style (its weight) from lists, and set its size and line height, from the new Font section in Settings, or go back to the default; `weight` under `[font]` in `config.toml` sets the style too
- Draw the rest of the app in a font of your own, picked in Settings → Font → Interface or set with `ui_font` in `config.toml`
- Visr looks for a newer herdr-core when it opens and points to it with a dot on the toolbar's menu button and an Update herdr-core item
- Ten well-known themes built in: Ayu, Catppuccin Mocha, Dracula, Gruvbox, Nord, One Dark, Rosé Pine and Tokyo Night (dark), and Catppuccin Latte and GitHub Light (light)

### Changed

- Subagents show only in the graph, not in the sidebar; the session they work for turns to the blocked color when one of them needs you
- Use Solar Linear icons for interface controls and Settings sections while keeping file icons and editor logos
- **Breaking:** Visr always follows the system, with a theme you pick for dark and another for light, in Settings or as `dark` and `light` in a `[theme]` table in `config.toml`; an earlier `theme = "…"` line is used only while the system has that theme's appearance
- Dark and light each have a Custom theme of their own
- A theme that is missing or can't be read falls back to the default for the system's appearance
- Themes in Settings preview their colors in cards that use their own accent for the outline and shrink slightly while pressed
- Settings fades in when it opens on macOS, unless the system reduces motion
- A new look for the whole app, after Cloudflare's Kumo: denser lists, thin edges, and blue only for the main action; Settings groups its options in cards, and menus ease out when they close, unless the system reduces motion
- About Visr shows the app's icon over its versions, with a link to the source code
- Shortcuts are drawn as keys in menus, in the Keyboard section of Settings and where no terminal is open
- The ring around a control shows only when you reach it with the keyboard, except on text fields and lists
- `default` and `default_light` have new neutral colors with a blue accent, in the terminals too
- **Breaking:** themes have three new colors, `surface_input`, `border_input` and `button_primary_text`, `surface_sunken` is now the page behind the cards in Settings, and an error's text is `status_blocked` over `surface_error`; a theme that sets `button_primary` should set `button_primary_text` too, or its button labels take the default's color

### Removed

- **Breaking:** the `midnight`, `ember`, `paper` and `mist` themes; a `config.toml` that names one shows the default that matches the system until you pick another

### Fixed

- Alt+Backspace deletes a word in the terminal; on macOS, Option with the left and right arrows moves by word, and Cmd with Backspace or those arrows deletes the line or goes to its ends
- Keep subagents' saved splits and sidebar positions when the graph hides their rows
- Keep the terminal visible if herdr-core fails to close it
- Return keyboard focus to the terminal when its graph closes automatically
- Sidebar folders animate when they close as well as when they open
- Changing the dark or light theme keeps the other choice, and editing Custom preserves colors reloaded from disk
- A wallpaper is one picture across all the panes of a split, instead of repeating in each
- The screen that installs herdr-core switches between dark and light with the system, as the rest of the app does
- Closing a split no longer jumps at the end: the pane that stays grows smoothly to its full size
- Panes keep the same margin from the sidebar as from the side panel and the window's edges

## [0.3.0] - 2026-12-16

### Added

- Change the look from inside Visr: Settings (Cmd+, on macOS, Ctrl+Shift+, elsewhere, and in the app menu and the toolbar's menu) opens in its own window, which stays above Visr's, and its Appearance section lists the themes with a preview of their colors, makes a Custom theme from any built-in one with its main colors edited, and sets a wallpaper from an image on your computer, with dim
- Set a wallpaper in `config.toml` with a `[wallpaper]` table: image and dim
- A configured wallpaper shows only behind the terminals, which are see-through over it; the sidebar, side panel and menus keep the theme's colors
- Four new built-in themes: `midnight` and `ember` (dark), `paper` and `mist` (light)
- Visr has its own app icon, a helmet visor, on macOS and Windows

## [0.2.0] - 2026-11-26

### Added

- Cmd+Q quits Visr on macOS, and Ctrl+Shift+Q on Windows
- About Visr in the Visr menu on macOS shows the app and herdr-core versions
- Group tabs and terminals into folders in the sidebar, and collapse, rename or reorder them,
  and a terminal from another folder opens in a tab of its own
- Make a new folder with Cmd+Option+N / Ctrl+Shift+O, and move the active tab into one with
  Cmd+Shift+N / Ctrl+Shift+N
- Collapse or expand the active tab's folder with Cmd+Option+F / Ctrl+Shift+F, and take the tab
  out of its folder with Cmd+Option+U / Ctrl+Shift+U
- A collapsed folder shows how many of its sessions are blocked
- Drag sessions and folders in the sidebar to reorder them, or to move sessions into and out
  of folders

### Fixed

- A tab whose program ends stays where it was in the sidebar, instead of moving to the end
- Renaming a terminal while no tab is open takes your typing right away, without a click
  first

## [0.1.1] - 2026-11-16

### Added

- Install Visr on Windows with a setup that adds it to the Start menu and the Apps list

### Fixed

- Terminals no longer flash when you create a tab or switch between tabs

## [0.1.0] - 2026-11-15

### Added

- Terminals from herdr-core in tabs and splits
- Visr offers to install herdr-core when it is missing or out of date
- File and changes panels for the active terminal's folder, updated when a command runs or finishes
- Open a terminal's folder in an installed editor
- Changes to `config.toml`, including the `theme` line, apply as soon as you save it
- Dark and light built-in themes that follow the system appearance, and a `theme` setting in `config.toml` to pick one
- Reload the theme with a shortcut, so edits to its file show without a restart
- Your own themes in the `themes` folder next to `config.toml`

[Unreleased]: https://github.com/atleugim/visr/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/atleugim/visr/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/atleugim/visr/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/atleugim/visr/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/atleugim/visr/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/atleugim/visr/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/atleugim/visr/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/atleugim/visr/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/atleugim/visr/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/atleugim/visr/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/atleugim/visr/commits/v0.1.0
