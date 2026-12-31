# visr

A native desktop app for the terminals that herdr-core runs.

herdr-core (`hc`) owns the terminals: it starts the programs, keeps their output and history, and
reports their status (working, blocked, done). Visr is the window onto them. It draws the
terminals, lays them out in tabs and splits, and shows at a glance which ones need a person.
Quitting Visr leaves the terminals running in the core. Closing a pane, a tab or a sidebar row ends
its terminals, after asking when a program runs in the foreground of one. The layout itself is saved
in the core.

Built with Rust and [GPUI](https://github.com/zed-industries/gpui), Zed's UI framework. Cargo
workspace, edition 2024, resolver 3. Targets macOS and Windows; CI and releases cover both.

## Core principles

- **Correct, then simple, then fast, and all three before handing off.** A change isn't done
  until it is right on all platforms, reads clearly, and costs nothing it doesn't need to.
  Review your own diff once more before calling it finished.
- **Smallest change that solves the problem.** No speculative abstractions, options, or error
  handling for cases that can't happen. Don't abstract before the third use. No drive-by
  refactors. Mention problems you notice outside the task, and leave them for their own change.
- **Performance is a feature.** Visr sits in front of programs people watch all day. Rendering,
  input, and terminal output are hot paths: no blocking I/O, no per-frame allocations you can
  avoid, no work repeated every frame that could be done once. Measure before you optimize
  anything else.
- **Keep the user in control.** Shortcuts always work. Motion respects the system setting. A
  terminal is never killed or hidden without the person asking.
- **Clarity over cleverness.** Name things after what they mean, not how they work.

## Crate layout

```
crates/
  app/        binary `visr`: window, workspace (sidebar, panes, panels), setup, startup
  ui/         the design system: tokens, typography, icons, buttons, menus, text input, motion
  theme/      the theme file format: parsing, validation, fallback, and the built-in themes
  app-state/  what the app knows about the core's terminals, and the tabs-and-splits layout model
  config/     built-in defaults per OS plus the user's `config.toml`: font, keybindings, theme name
  hc-client/  blocking client for herdr-core over one framed connection (std threads + channels)
  hc-proto/   the wire format: frame codec, JSON-RPC, and the params and results we use
  term/       one terminal's screen over alacritty_terminal: grid, palette, keys, mouse
```

Dependency direction is strict. **NEVER** create a back edge:

```
app → ui, theme, app-state, config, hc-client, hc-proto, term, gpui
ui → theme, gpui
config → theme, term
app-state → hc-proto
hc-client → hc-proto
term → alacritty_terminal
```

- **Only `app` and `ui` depend on `gpui`.** Every other crate is plain Rust that builds without
  a window. If a library crate seems to need a GPUI type, the logic belongs in `app`, or the type
  becomes a plain struct that `app` converts.
- **`ui` is the design system and knows nothing else.** It has no idea that the core, the config
  or its files exist. It turns the active `theme::Theme` into GPUI values, and owns the fixed
  tokens (spacing, radii, font sizes, durations), every shared component, the icon set and the
  motion module. Components take plain data and callbacks, never app state. `app` builds screens
  out of `ui` and never styles from scratch.
- **`theme` is data, not drawing.** It defines what a theme file contains, parses and validates
  it, fills gaps from the built-in default, and ships the built-in themes. It does no file
  lookup (that is `config`'s job) and knows no GPUI types: colors are plain RGBA.
- **Only `term` names `alacritty_terminal`.** Other crates go through `term`'s own types and never
  see alacritty's.
- **`hc-proto` does no I/O.** It encodes, decodes and declares types. `hc-client` does the I/O and
  runs no async runtime: it uses threads and channels, so any executor can drive it.
- **`app-state` is pure models.** No I/O, no clock, no GPUI. It applies core events and edits the
  layout, and that's where layout and terminal-list logic lives.
- **`app` is the only place that touches the platform**: windows, focus, clipboard, child
  processes, and installing herdr-core.

### When to add a crate

Split a crate out of `app` when its code has a clear owner and a second consumer, not before.
The next expected splits:

- `views`: workspace, sidebar, panes, panels, setup. `app` keeps `main`, the window and the
  wiring. The graph becomes `app → views → ui`, with `views` on `app-state`, `config`,
  `hc-client` and `term`.
- External integrations (editors, git, installers) each start as a module in `app` with no GPUI
  in it, and move into their own crate when a second crate needs them.

## Architecture rules

- **The core is the source of truth.** Terminals, their status and the saved layout come from
  herdr-core's event stream. Don't keep a second copy that can drift. Change things through the
  core's methods and let the event come back.
- **Protocol types declare only what we read.** Unknown fields are skipped, so new core fields
  don't break us. Types are written from traffic seen from a real herdr-core. **NEVER** declare
  fields or messages you haven't seen. The protocol generation changes only
  together with the core.
- **Never block the UI on the core for long.** Client calls block and time out. A single call
  made directly from a key press or click is acceptable. Anything repeated, slow, or done at
  startup runs on the background executor, and its result is applied back in an entity update.
  Streams are awaited, never polled in a loop. **NEVER** call the core or touch the filesystem
  from `render`.
- **Store every task.** A spawned `Task` lives in a field of the entity that started it, so
  dropping the entity cancels it. **NEVER** `detach()` work that touches state. Anything a cancel
  must stop, like a child process, starts in the foreground continuation, not inside a background
  future that keeps running after its task is dropped.
- **Reuse before you build.** Shared elements, icons, menus, text input, theme values and motion
  live in `ui`, one place each. Look there first, and extend what exists instead of writing a
  sibling. A component used once can live in `app`; on its second use it moves to `ui`.
- **No hardcoded colors.** Every color, in the chrome and in the terminals, comes from the active
  theme (see Themes). Code names a color by its role, never by its value. Sizes that other code has to line up with (title bar, pane edges,
  title bar buttons) are named constants in `ui` derived from each other, never a second literal
  that happens to match. A literal size is fine for a local detail nothing else lines up with.
- **Motion goes through `ui::motion`.** Every animation uses its tween and its duration, which is
  zero when the system asks for reduced motion. While something moves, terminal grids keep their
  size and resize once at the end. Request animation frames only while a tween runs.
- **Keyboard first.** Every action has a keybinding in `config`, and works whether or not a
  terminal is open. Shortcuts never reach the terminal program. A focused text field keeps its
  own keys.
- **Every platform builds clean.** CI runs clippy with `-D warnings` on macOS and Windows. Code
  under `#[cfg(…)]` or `cfg!(…)` must leave nothing unused on the other platforms. Keep
  platform-specific behavior in small functions around a platform-free core.
- **Generated files are regenerated, never edited.** A generated file says so in its header and
  names its script under `scripts/`. Bundled fonts and icon packs ship with their license.

## UI guidelines

Visr is a tool people keep open all day next to their terminals. The UI stays quiet, dense and
predictable: the terminals are the content, and everything else gets out of their way. It is
also polished: a rough edge in something people look at all day is a bug, not a detail.

### Polish

- Everything lines up. Edges, baselines and icons sit on the same grid, and padding is the same
  wherever the same kind of thing appears.
- Nothing jumps. Layout doesn't shift when content loads, a hover appears or a label changes
  length. Space for a badge, a spinner or a status is reserved before it shows.
- No flashes. The theme is loaded before the first frame, so the window never shows a default
  color first. Switching themes, by hand or when the system appearance changes, repaints in one
  frame.
- Every state is designed: hover, pressed, focus, disabled, selected, empty, loading and error.
  Nothing falls back to an unstyled default.
- Motion is short and purposeful, and only explains a change (something opened, moved or
  appeared). Nothing animates for decoration.
- A visual change is checked in at least one dark and one light theme, and on both platforms,
  before it's done. The PR shows before and after.

### Themes

Visr's look is fully driven by themes. A theme is a TOML file that sets every color role, for the
chrome and for the terminals. Changing the theme never needs a rebuild.

- Visr always follows the system appearance, live. The `[theme]` table of the user's `config.toml`
  names the theme for each: `dark = "tokyo_night"` and `light = "github_light"`. A missing key is
  `default` or `default_light`. A theme only works for its own appearance.
- `config` looks the name up in the user's themes folder (`<config dir>/themes/<name>.toml`)
  first, then in the built-in themes. A user file with a built-in's name replaces it.
- A theme file has a `[meta]` table (`name`, `appearance = "dark" | "light"`), a `[ui]` table of
  chrome roles and a `[terminal]` table with the 16 ANSI colors plus foreground, background,
  cursor and selection. Colors are `#rrggbb` or `#rrggbbaa`.
- A user theme may set only some roles. Every missing role is filled from the built-in theme of
  the same appearance, so a partial theme always renders. Unknown keys and invalid values are
  reported to the person once, by key and file, and the rest of the theme still applies. A
  theme that is missing or can't be parsed at all falls back to the default that matches the system,
  with the same kind of message.
- The built-in themes live in `crates/theme/themes/` and are embedded in the binary. `default`
  is dark and has a light sibling, `default_light`. Both set every role: adding a role means
  adding it to every built-in theme in the same change. A built-in theme with a missing or
  unknown key is reported at startup like a user theme would be, so it shows up the first time
  the app runs.
- Adding a role is a decision: it is a new knob every theme author will see. Prefer an existing
  role. A new one gets a `///` comment saying where it is used, and a line in `CHANGELOG.md`,
  because it changes the theme format.
- The theme format is documented in `docs/themes.md`, with every role, where it shows, and a
  complete example file. A change to the format updates that page in the same commit.

### Tokens

- Colors come from the active theme, through `ui`. A screen in `app` never invents one.
- Everything else is a fixed token in `ui`, the same in every theme: spacing, radius, border
  width, icon size, font size, line height, shadow and duration. Themes change color, not
  layout, so alignment never depends on which theme is active.
- Spacing follows one scale on a 4 px base, through GPUI's own steps (`gap_1` = 4, `px_2` = 8,
  `p_3` = 12, …).
  Font sizes and radii have their own short scales. A value between two steps is a sign the
  layout is wrong, not that the scale needs a new step.
- Color roles are named for their purpose, not their hue: `text_muted`, `surface_raised`,
  `border_focused`, `status_blocked`, never `gray_400`. No component checks which theme or
  appearance is active.
- The chrome uses `[ui]` roles only, and the terminal grid uses `[terminal]` colors only. Neither
  borrows from the other, so a theme author can tune one without breaking the other.

### Design system

Every screen is assembled from `ui`. **NEVER** invent an interface: no new look, color, size,
radius, shadow or hover style in `app`. The look follows Cloudflare's
[Kumo](https://github.com/cloudflare/kumo), adapted to GPUI and to Visr's density.

It has four layers, and each one uses only those above it:

1. **Tokens**: `ui::tokens` (sizes, radii, text sizes) and `ui::colors::Colors` (theme roles).
2. **Atoms**: one control or mark.
3. **Molecules**: atoms put together for one job.
4. **Screens**, in `app`: layout, data and callbacks. They place components and don't draw.

What there is, and when to use it:

| Need                                       | Use                                              |
| ------------------------------------------ | ------------------------------------------------ |
| The main action of a screen, one at most   | `button::Button` with `Primary`                  |
| Any other action                           | `button::Button` with `Secondary`                |
| A button in a bar or a header              | `button::ghost_button`, `button::icon_button`    |
| An interface icon                          | `icons::icon` with Solar Linear and `IconSize`    |
| The app's own icon                         | `icons::app_icon`                                |
| The logo of an agent or a model            | `logos::Logo`                                    |
| The icon of a file or a folder in a list   | `file_icons::file_icon`                          |
| A setting that is on or off                | `switch::Switch`                                 |
| A number in a range                        | `slider::Slider`                                 |
| One of some choices                        | `select::Select`                                 |
| Typed text                                 | `text_field::TextField` in a `field_frame`       |
| A theme to pick                            | `theme_card::theme_card`                         |
| A color                                    | `color_picker::ColorPicker`, `swatch`            |
| A link out of the app                      | `link::Link`                                     |
| A shortcut                                 | `kbd::Kbd`                                       |
| A hint on hover                            | `tooltip::tooltip`                               |
| What a setting does, beside its name       | `info_tip::InfoTip` in `info_tip::explained`     |
| A count, or a state shown by color         | `badge::badge`, `badge::dot`                     |
| A session's status as an icon              | `status::status_icon`                            |
| A session's status as a dot in a row       | `status::StatusDot`                              |
| A node of a graph                          | `node_card::node_card`                           |
| News of a session, over the window         | `notice_card::notice_card`                       |
| Text outside a control                     | `text::{title, heading, body, group_label, note, warning, caption}` |
| A place with nothing in it                 | `text::empty_state`                              |
| A formatted text to read, such as Markdown | `document::document_block`, one for each part    |
| A row of a changed file, side by side      | `diff::diff_row`                                 |
| Where a size can be dragged                | `resize_line::resize_line`                       |
| A row of a list                            | `row::list_row`; `row::row_frame` if it isn't clicked |
| The row the keyboard is on, in a long list | `row::row_ring`                                  |
| A button a row shows on hover only         | `row::RowReveal`                                 |
| A setting with its control                 | `row::setting_row`                               |
| A group of settings on a page              | `card::card_row`, one for each row               |
| A pane's frame and the bar along its top   | `card::pane_frame`, `pane_header`, `lifted_pane` |
| What surrounds the panes in a see-through window | `card::window_frame`                  |
| An error, or a program's output            | `card::banner`, `card::log_box`                  |
| A menu                                     | `menu::menu_panel` with `menu_item`, in a `popup` |

Before writing UI:

1. Find the need in the table and use that component. If it almost fits, add a variant to it.
2. If nothing fits, compose existing components in `app`.
3. Only if that can't work, add a component to `ui`, with every state and only tokens, and add its
   row to this table in the same change. Tell the person why nothing that exists was enough.

- Both sizes of a control come from `tokens::ControlSize`: `Small` inside a row, a header or a
  bar, `Base` everywhere else.
- `app` sets layout (width, margin, padding, gap), the background of a window or page, and text
  sizes and text colors from tokens and roles. It never draws a control, a card, a border or a hover
  of its own. The exceptions already there are the sidebar's drop markers and the tree lines, which
  nothing else looks like.
- `crates/app/src/design_rules.rs` fails `cargo test -p visr` when a screen styles something with a
  value of its own. Fix the screen. **NEVER** loosen the rule to get past it.

### Components

- A component in `ui` is a `RenderOnce` element, or a function that returns a styled element for the
  caller to fill, built from plain data and callbacks. It holds no app state, calls nothing outside
  `ui`, and lets the caller own any state that outlives a frame.
- One component per concept. Variants (primary, subtle, danger; small, medium) are an enum
  parameter, not a sibling component.
- Every interactive component draws all its states from tokens: default, hover, pressed, focused,
  disabled and, where it applies, selected. A state it can't show is a bug.

### Interaction

- Everything works from the keyboard. Focus is always visible, moves in reading order, and is
  never lost when something opens or closes: closing a menu, dialog or pane returns focus to where
  it came from.
- Hit targets are at least 24 px tall even when the drawn element is smaller.
- Anything that can be clicked shows the pointer it needs and reacts on hover within the same
  frame.
- The window shows shortcuts only in the Keyboard section of Settings, read from `config`. Its menus,
  tooltips and buttons name the action and leave its shortcut out. The macOS menu bar shows its own.
- Destructive actions (killing a terminal, closing a tab with running programs) ask once, name
  what will be lost, and offer the safe option as the default.

### Status

- A terminal's status (working, blocked, done, exited) is shown by color **and** a second cue
  (icon, shape or label), so it reads without color vision and in either theme.
- Status that needs a person, such as blocked, is the most visible thing on screen. Everything
  else is quieter than it.
- Every view has its empty, loading and error states designed, not left blank. An error says what
  failed and what to do next, in one or two sentences.

### Text

- Sentence case everywhere: "Close tab", not "Close Tab". No trailing period on labels, buttons
  or menu items. Tooltips and messages that are full sentences end with one.
- Short, plain words that name the result: "Split right", not "Perform horizontal split".
- Long names (paths, branches, commands) truncate in the middle and show the full value in a
  tooltip.

### Platform

- Follow each platform's window conventions: traffic lights and title bar on macOS, caption
  buttons on Windows, and each platform's primary modifier (⌘ or Ctrl) in shortcuts.
- Respect the system's reduced-motion, contrast and font-scaling settings. Text sizes come from
  tokens that scale with the user's font size setting.

## Rust guidelines

### Types

- Let the type system rule out bugs. Prefer an enum over a `bool` or a string with special values,
  and `Option<T>` over sentinel values (`0`, `""`, `-1`).
- Don't let values of the same type sit next to each other where they can be swapped. More than a
  handful of arguments, or two neighbors of one type (two `bool`s, two `String`s), means a struct
  with named fields. No builders for internal structs.
- Keep fields private, and the narrowest visibility that compiles (`pub(super)`, `pub(crate)`).
- Derive `Debug`, `Clone`, `PartialEq` and `Eq` on data types where they make sense. Add `Default`
  only when there's a real default.

### Errors

- **NEVER** use `.unwrap()`. Propagate with `?`, handle the error, or use
  `.expect("…")` with a message saying why it can't fail. `Mutex::lock().unwrap()` and
  `Condvar::wait(…).unwrap()` are the accepted exceptions: a poisoned lock means another thread
  already panicked.
- Library crates return their own error enums. In `app`, an error that reaches a person becomes a
  full sentence that says what failed and, when it helps, what to do.
- Don't add `thiserror` or `anyhow` without asking (see Dependencies). A hand-written `Display`
  is a few lines.
- Behavior-preserving refactors keep the same errors, in the same order, with the same side
  effects.

### Functions

- One job per function. Return early, use let-else, and keep nesting shallow.
- Borrow (`&T`, `&str`, `&[T]`) unless the function has to own the value.
- Pull decisions out of render and platform code into pure functions, so they read on their own.
- Prefer iterators and adapters when they read clearer than a loop. A `for` loop that returns
  early, or collects errors in order, is fine.
- Extract a repeated subexpression into a named variable or helper.

### Memory and performance

- No avoidable allocation in hot paths (render, terminal output, key handling): prefer `&str` to
  `String`, use `Cow<'_, str>` when ownership is only sometimes needed, and `Vec::with_capacity`
  when the size is known.
- Clone explicitly and only when needed. Watch for clones hidden in closures and per-row maps.
- Cache what a frame would otherwise recompute, and invalidate it on the event that changes it.
- Parallelism comes from GPUI's executors and plain threads. Don't add `tokio` or `rayon`.

### Concurrency

- UI state lives in GPUI entities and changes only through `update`. Background work hands
  results back. It never shares mutable UI state.
- Use channels for message passing. Hold a `Mutex` only briefly, and never across a blocking call.

### Unsafe

- **NEVER** write `unsafe` without need, and every block gets a `// SAFETY:` comment stating the
  invariant. FFI declarations live inside the `cfg`'d function that uses them.

### Imports and dependencies

- Standard library first, then external crates, then local modules. Let `rustfmt` order them.
- No wildcard imports, except preludes, `use super::*` in a module's own submodules,
  and constant-only modules such as a theme.
- **No new dependency without asking.** Propose it first, with why std or 20 lines of our own
  won't do. Prefer what's already in the tree. Shell out to the user's own tools (`git`, `curl`,
  editors) rather than linking a library for them. Pin versions in the workspace `Cargo.toml`
  (`[workspace.dependencies]`), and let `Cargo.lock` follow through `cargo`, never by hand.
- **Git dependencies are pinned by `rev`.** `gpui` and anything else taken from a git repository
  names an exact commit, never a branch. Moving to a newer commit is its own `build:` commit that
  says why.
- Every dependency's license must be compatible with ours (see License).

## Documentation and comments

- All code, comments and docs are in English. **NEVER** use emoji in code, comments, commits or
  docs. UI glyphs (⌘, nerd font icons) are the exception.
- Every module starts with a `//!` line saying what it is. Every type, and every function whose
  behavior isn't obvious from its name, gets a `///` comment: one or two plain sentences on what
  it is for, or why it's done this way, and what a caller has to know.
- Comments explain _why_, never _what_ the next line does. Keep them true when the code changes.
- **NEVER** commit commented-out code, `dbg!`, or stray `println!`/`eprintln!`.
- Crates have no `examples/` directories.

## Security

- Processes and the network are untrusted. Anything downloaded to run, like the herdr-core
  installer, goes into a private folder, is written to a new file, and runs from that file,
  **NEVER** piped into a shell. https is required for herdr's own servers.
- Run a program by the exact name you mean. Never a generic name another tool could answer to.
- **NEVER** commit secrets, tokens or personal data, and never log terminal contents.
- Paths and names from the core, the filesystem or git are data. Pass them as arguments, never
  through a shell string.

## License

Visr is licensed under the GNU General Public License, version 3 or any later version (`LICENSE`).
Every crate declares `license = "GPL-3.0-or-later"` through `license.workspace = true`.

- Contributions are accepted under the same terms. `CONTRIBUTING.md` says so, and no other license
  header or notice is added to our files.
- A new dependency, font, icon pack or other bundled asset must be under a license compatible with
  GPL-3.0-or-later: MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0 or OFL-1.1 (fonts
  only). Bundled assets (fonts, icon packs, images) may also be under CC0-1.0, CC-BY-4.0, the
  Unlicense or Powerline's "Free License". Each asset keeps its license or notice file next to
  it, which must also carry the attribution CC-BY-4.0 requires.
  **NEVER** add GPL, LGPL, AGPL, MPL or unlicensed code without asking. Copying code from
  elsewhere counts too: keep its notice and note where it came from.

## Crate publishing

Visr ships as an app, not as libraries. Every crate sets `publish = false`, so nothing reaches
crates.io by accident. Changing that for a crate is a decision for the maintainer.

## Building and checks

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo run -p visr            # needs herdr-core installed; Visr offers to install it if missing
```

All but the last are the CI steps. Clippy stays clean with `--all-targets`, and **NEVER** silence it
with `#[allow]`. Fix the code instead: `too_many_arguments` means a struct. The one exception is a
platform-only `#[cfg_attr(…, allow(…))]` with a comment saying why.

Agents don't launch the app or any long-running process. Ask the person to run it, and list the
manual checks the change still needs (what to click, what to look for).

Environment: `VISR_CONFIG` points at another config file, and its folder's `themes/` is used
for user themes. `VISR_HERDR_RELEASES_URL` points the
installer at a mirror or a `file://` fixture, and the app warns when it is set.

## Code style

- 2-space indent and 100-column lines (`rustfmt.toml`). snake_case for functions and modules,
  PascalCase for types, SCREAMING_SNAKE_CASE for consts.
- Module order: `use` block, `const`s, types, impls, and private helpers last.
- In render, prefer `.when()`, `.children(option)` and `.map()` over branching.
- Edit files with an editor tool, not `sed`/`perl` one-liners on source.
- Split a file before it grows past ~1000 lines.

## Branches

- `dev` is the only long-lived branch and the repository's default. Every PR targets it, and
  releases are tagged on it. `## [Unreleased]` in `CHANGELOG.md` lists what is on `dev` since the
  last tag.
- Work branches start from `dev` and are named `feat/…`, `fix/…`, `chore/…`, `docs/…` or `ci/…`.
- Nothing is pushed directly to `dev`. Everything goes through a PR, and PRs are squash-merged.

## Commits

Agents commit only when the person they work for asks, and show the full message first. Agents
**NEVER** push, open PRs, merge or tag unless the person explicitly asks for it in the task.

Conventional Commits: `type(scope): description`, imperative, lowercase, no trailing period,
header ≤ 72 characters. Add a body (lines ≤ 100) only when the header doesn't make the reason
clear. Breaking changes get `!` and a `BREAKING CHANGE:` footer. The scope is the crate (`app`, `ui`, `theme`,
`app-state`, `term`, `config`, `hc-client`, `hc-proto`) or `release`. `ci:`, `build:` and `docs:`
take no scope. Each commit builds and passes the checks on its own, and one commit does one thing:
a refactor and a feature are two commits.

Whether a commit carries an AI attribution trailer (such as `Co-Authored-By`) is up to the
contributor who makes it.

## Pull requests

The PR title follows the same Conventional Commits rules as a commit header, because a squash merge
turns it into the commit on `dev` and into that PR's line in the release notes, so it names the
change in words a reader of the release page understands. The PR body follows
`.github/pull_request_template.md`: Summary, Changes, Breaking changes, and Screenshots /
Additional context.

Summary is one or two sentences on why the change is needed and what a person gets out of it. The
bullets go under Changes, one per behavior change. They are lowercase, imperative and one line
each, and they describe behavior rather than files. Screenshots of a visual change go under the
screenshots section, with before and after in a dark and a light theme. State which platforms you
ran it on.

## Changelog

`CHANGELOG.md` follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/). A change someone using Visr can notice adds an
entry to `## [Unreleased]` in the same commit, under `Added`, `Changed`, `Deprecated`, `Removed`,
`Fixed` or `Security`. The changelog is the human record of each version. It does not feed the
release notes, which GitHub generates (see Releases), and these rules still apply.

- One short line per entry, saying what a person can now do or what no longer goes wrong, in
  their words: "Split panes open in the focused terminal's folder", not "pass working_dir to
  start".
- Leave out refactors, CI and anything else nobody using the app can observe.
- Newest version first. Each version heading links to its diff at the bottom of the file.

## Releases

Only the maintainer cuts releases, and only the maintainer's request starts one. **NEVER** bump the
version, date a changelog section or tag as part of another change.

When the maintainer asks for the release PR, it goes into `dev` from `chore/release-X.Y.Z` with one
commit, `chore(release): bump visr to X.Y.Z`:

- Bump `[workspace.package].version` in the root `Cargo.toml` and refresh the lockfile with
  `cargo update --workspace --offline`. Only the `version` lines of the workspace crates in
  `Cargo.lock` may change.
- In `CHANGELOG.md`, rename `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD`, open a new empty
  `## [Unreleased]` above it, and update the links.
- While on 0.x, a `feat` since the last release bumps the minor version, and fixes alone bump the
  patch, unless the maintainer names another version.

The maintainer's tag on the merged commit builds a draft release. It is published once the
maintainer signs it, and only then is the Homebrew cask in `atleugim/homebrew-tap` updated. The
release notes are GitHub's generated list of the PRs merged since the previous tag. The cask depends
on the dmg's name and on the bundle identifier, so a PR that changes either one says so in its
description.

Signing: the macOS app is ad-hoc signed (`codesign --sign -`) and not notarized, and the Windows
executables are unsigned. The README tells people how to open a build the first time on each
platform. Adding real signing later only changes the release workflow.

## Before you say it's done

- [ ] `cargo fmt --all --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes, with no new `#[allow]`
- [ ] Platform-specific code leaves nothing unused on the other platforms
- [ ] No `.unwrap()` (lock and condvar poisoning aside), no `unsafe` without
      `// SAFETY:`
- [ ] Every new module opens with a `//!` line, and new types and non-obvious functions have `///`
- [ ] No hardcoded colors, no duplicated alignment literals, no styling outside `ui`'s tokens
- [ ] `cargo test -p visr design_rules` passes, and new UI reuses the components in the design
      system's table
- [ ] New or changed components show every state and work from the keyboard
- [ ] Visual changes were checked in a dark and a light theme; theme format changes update every
      built-in theme and `docs/themes.md`
- [ ] No commented-out code, `dbg!`, stray prints, emoji or secrets
- [ ] No new dependency that wasn't agreed on
- [ ] A change a person can notice has its line under `## [Unreleased]` in `CHANGELOG.md`
- [ ] The manual checks the change still needs are listed for the person running the app

**Remember:** clarity and maintainability over cleverness, and the smallest change that does the
job.
