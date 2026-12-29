# Themes

Visr's look is driven by themes. A theme is a TOML file that sets every color of the chrome and of
the terminals. Changing the theme never needs a rebuild.

## Choosing a theme

Visr follows the system appearance, and switches live when it changes. The `[theme]` table in
`config.toml` names the theme for each one:

```toml
[theme]
dark = "tokyo_night"
light = "github_light"
```

A missing key is `default` for `dark` and `default_light` for `light`. Each theme is made for one
appearance, set in its file, and works only for that one.

Earlier versions wrote a single `theme = "tokyo_night"`. Visr still reads it: the theme is used for
its own appearance, and the default for the other.

**Going back to an older Visr:** back up `config.toml`, then replace the entire `[theme]` table
with a single `theme = "…"` line before the first table header. Pick a theme available in that
version, or omit the line to use its defaults. Leave other sections and the files in `themes/`
in place. An older Visr expects a string and cannot read the config with the `[theme]` table.

The name is the file name without `.toml`. Visr looks for `<config dir>/themes/<name>.toml` first,
then among the built-in themes, so a user file with a built-in's name replaces it. The config
folder is the one holding `config.toml`: `~/.config/visr` on macOS and Linux, `%APPDATA%\visr` on
Windows, or the folder of the file `VISR_CONFIG` points at.

The built-in themes are:

- Dark: `default`, `ayu`, `catppuccin_mocha`, `dracula`, `gruvbox`, `nord`, `one_dark`, `rose_pine`
  and `tokyo_night`.
- Light: `default_light`, `catppuccin_latte` and `github_light`.

All but the two defaults are ports of well-known themes. Their terminal colors are the originals'.
In the chrome, a color that was hard to read is a lighter or darker shade of the original.

### Applying changes

Visr reads `config.toml` again as soon as it is saved (or, if Visr could not watch its folder,
when the window becomes active), and a changed `[theme]` applies then. Visr does not watch the
files in `themes/`. After editing a theme file, press the `reload_theme` shortcut. By default it is
`cmd-shift-r` on macOS and `ctrl-shift-r` elsewhere, and `reload_theme` under `[keys]` in
`config.toml` changes it.

### The Appearance settings

The Appearance section of the Settings window (the `open_settings` shortcut, `cmd-,` on macOS and
`ctrl-shift-,` elsewhere, also in the app menu on macOS and at the foot of the sidebar) changes all
of this without editing a file. Settings opens in a window of its own that stays above Visr's
window, and the terminals show each change while it stays open. It lists
every theme it finds and a Custom for each appearance, and sets the wallpaper: it copies the image you
choose into `wallpapers/` next to `config.toml`, with dim. On macOS a HEIC photo is copied as a
JPEG, made with the system's `sips`; Windows can't read HEIC, so choose a JPEG or PNG there.

The themes are cards in two strips that scroll sideways: the ones for a dark system and the ones for
a light system, with one picked in each. Each card shows the theme's terminal text, selection,
accent and ANSI colors.

Each strip ends with a Custom, the one theme whose colors you edit there. Picking it the first time
makes it a copy of the default; "Based on" starts it again from any built-in theme of the same
appearance, and asks first when that would replace colors you set. The colors shown are those of the
Custom you clicked last, and a change to the one the system isn't using shows on its card. It edits
nine colors: the background and sidebar, text, muted text, the focused pane edge, the accent, and
the terminal's text, background, cursor and selection. Changing
the accent also picks the label color that reads best on it.

Changes show at once and are saved a moment later. Wallpaper and theme changes edit `config.toml`
in place and keep its comments and other keys. Each Custom is saved as a complete
theme file, `themes/custom_dark.toml` or `themes/custom_light.toml`, which `[theme]` then names.
Visr starts those files with the line `# Written by Visr's settings, format 2.` and rewrites only
files that begin with it, or with the `# Written by Visr's settings.` of earlier versions. If you
wrote one of them yourself, Visr shows it as Custom but doesn't save over it. Remove that line to
keep a file as it is. The `themes/custom.toml` of earlier versions is the Custom of its own
appearance until you edit it; the edit is saved in the new file, and the old one is left alone.
Built-in themes are never
written to disk.

## The file

A theme file has three tables.

```toml
[meta]
name = "My theme"
appearance = "dark"

[ui]
# chrome roles

[terminal]
# terminal colors
```

Colors are strings, `#rrggbb` or `#rrggbbaa`.

### `[meta]`

| Key          | Meaning                                                                          |
| ------------ | -------------------------------------------------------------------------------- |
| `name`       | A label for the theme. The file name is what `[theme]` refers to.                |
| `appearance` | `"dark"` or `"light"`. Chooses the built-in theme that fills in missing roles.   |

### `[ui]`

The roles the chrome draws with. Only the chrome that sits on the terminal background (the
focused pane's title, the pane body, the startup screen) takes its colors from `[terminal]`.

| Role                   | Where it shows                                                                                                  |
| ---------------------- | --------------------------------------------------------------------------------------------------------------- |
| `surface`              | The window, the sidebar, the cards of the settings and a secondary button.                                      |
| `surface_hover`        | A row or a button under the pointer, and the filled part of a slider.                                           |
| `surface_active`       | The active row, the button of the open panel and a count's pill.                                                |
| `surface_hover_strong` | A button being pressed or under the pointer inside a row, a shell icon's backing, and the track of a switch that is off. |
| `surface_raised`       | Menus and other panels that float over the window, and the knob of a switch that is off.                        |
| `surface_raised_hover` | A menu row under the pointer.                                                                                   |
| `surface_sunken`       | The page behind the cards of the settings, the track of a slider, and a program's output.                       |
| `surface_input`        | The background of a text field, a select and a shortcut's keys.                                                 |
| `surface_error`        | The banner that reports an error, under text in `status_blocked`. A see-through tint of that color works in any theme. |
| `border`               | The edge of a pane, the divider lines and the separators of a menu.                                             |
| `border_input`         | The edge of a card, a menu, a field, a select, a secondary button, a shortcut's keys and a tooltip. A little stronger than `border`. |
| `border_focused`       | The edge of the focused pane, the back layer of the stack icon, a divider being hovered or dragged, where a dragged sidebar line will land, and the terminal dragged files will land on. |
| `border_snapped`       | A panel's edge while its width is the default one.                                                              |
| `text`                 | The main text of the chrome, the cursor of a text field, and the picked choice's mark.                          |
| `text_muted`           | Labels, icons and shortcuts that stay quieter than the main text.                                               |
| `text_secondary`       | Secondary text in the setup window.                                                                             |
| `text_link`            | A link, and the frame of an image that is one, when it has the keyboard.                                        |
| `text_warning`         | A warning message.                                                                                              |
| `selection`            | The selected text of a text field, and the link with the keyboard in a document.                                |
| `button_primary`       | The background of a primary button, a switch that is on, the dot of a waiting update, and the ring around the control the keyboard is on, the field being typed in or the picked theme. |
| `button_primary_text`  | The label of a primary button and the knob of a switch that is on. Set it whenever you set `button_primary`, so the label stays readable. |
| `git_modified`         | A modified file in the changes panel.                                                                           |
| `git_added`            | An added file in the changes panel.                                                                             |
| `git_deleted`          | A deleted file in the changes panel.                                                                            |
| `git_untracked`        | A renamed or untracked file in the changes panel.                                                               |
| `git_conflict`         | A file with a merge conflict in the changes panel.                                                              |
| `status_quiet`         | The dot of a terminal that has nothing going on.                                                                |
| `status_working`       | The dot of a terminal that is working.                                                                          |
| `status_blocked`       | The dot of a terminal that needs a person.                                                                      |
| `status_done`          | The dot of a terminal that is done.                                                                             |
| `status_exited`        | The dot of a terminal whose program has ended.                                                                  |

### `[terminal]`

The colors the terminal grids draw with. The grids use only these.

| Key          | Where it shows                                                                  |
| ------------ | ------------------------------------------------------------------------------- |
| `foreground` | The text of the grid, and the chrome around it that sits on the terminal background. |
| `background` | The grid, the pane body and the startup screen.                                 |
| `cursor`     | The cursor of the grid.                                                         |
| `selection`  | The selected text of the grid.                                                  |
| `ansi`       | A list of exactly 16 colors: normal 0-7 (black, red, green, yellow, blue, magenta, cyan, white), then bright 8-15 in the same order. |

Terminal colors are always drawn opaque. An `#rrggbbaa` value is accepted, but its alpha is
ignored. In `[ui]`, alpha is honored.

## Wallpaper

An optional `[wallpaper]` table in `config.toml` (not in a theme file) draws an image behind the
terminals.

```toml
[wallpaper]
image = "wallpapers/forest.jpg"
dim = 0.3
```

| Key     | Default | What it does                                                |
| ------- | ------- | ----------------------------------------------------------- |
| `image` | none    | The image file. Required: a table without it is an error.   |
| `dim`   | `0.0`   | From `-0.6` (lighter) to `0.6` (darker), to keep text readable. |

- A relative `image` path is read from the folder that holds `config.toml`.
- A leading `~` in `image` is your home folder.
- A `dim` outside `-0.6` to `0.6` is clamped, and Visr tells you once.
- Unknown keys in the table are an error.

### How the image shows

The image is drawn only behind the terminals, cropped to cover the whole area of the panes. In a
split, each pane shows the part of the image behind it, so together they show one picture, with
`dim` drawn over it. The gaps between panes keep the theme's colors. Each terminal's background is
drawn over the image at most 72% opaque, so the image shows through. In a see-through window it is
drawn as opaque as `[window]`'s `opacity` instead, and the graph and an open Markdown file have the
image behind them too. The sidebar, side panel, menus and other popups keep their theme colors,
exactly as without a wallpaper. Text colors are not changed, so choose `dim` for the contrast you
need.

## See-through window

An optional `[window]` table in `config.toml` makes the window see-through, so the desktop shows
behind the terminals:

```toml
[window]
opacity = 0.8
blur = true
```

| Key       | Default | What it does                                                         |
| --------- | ------- | -------------------------------------------------------------------- |
| `opacity` | none    | How opaque the backgrounds are, from `0.6` to `1`. Without it, opaque. |
| `blur`    | `false` | Blurs what shows through the window.                                 |

- `opacity` is the background of the terminals, the graph and an open Markdown file. The sidebar
  and side panel are always more opaque: half way from it to fully opaque. What surrounds the panes
  looks as they do, so it is all one surface. Text stays fully opaque. A row or a button that is
  active or under the pointer is a tint over them, so it lets the desktop through too.
- Over a wallpaper, `opacity` is how opaque the terminals' background is over the image: the
  lower it is, the more of the image shows.
- `opacity = 1` is the same as leaving it out: the window is opaque, a wallpaper keeps its usual
  72%, and `blur` has no effect.
- An `opacity` outside `0.6` to `1` is clamped, and Visr tells you once.
- On macOS the blur has a fixed radius of 50 points and keeps the theme's colors, through a private
  macOS call that other terminals use too; a later macOS could stop honoring it. Windows uses the
  system's blur.
- The panes' and the sidebar's menus are see-through too, a little less than the sidebar so they
  stay readable over text. The Settings and About windows stay opaque.
- A zoomed pane is as see-through as the others: the panes under it fade out while it is zoomed.
- The Window section of Appearance in Settings sets both, as the Opacity slider and the Blur
  switch. Blur is disabled while the slider is at Opaque.

## Partial themes and errors

A theme may set only some roles.

- Every missing role is filled from the built-in theme of the same `appearance`, so a partial
  theme always renders. Without `appearance`, the theme is treated as dark.
- A missing `name` or `appearance` in `[meta]` is reported. An `appearance` other than `dark` or
  `light` is reported too, and treated as dark.
- An invalid color falls back to the built-in value for that role. In `ansi`, each bad entry falls
  back on its own, while a list that does not have 16 colors falls back whole.
- Unknown keys are ignored.
- Each of these is reported once, as a message that names the file and the key. The rest of the
  theme still applies.
- A name with no theme file and no built-in theme, a file that is not valid TOML, or a theme made for
  the other appearance gives the default for that appearance, with a message.

## Example

A complete theme. It sets every role, with the values of the built-in `default`. Save it as
`<config dir>/themes/my_theme.toml` and set `dark = "my_theme"` under `[theme]`.

```toml
[meta]
name = "My theme"
appearance = "dark"

[ui]
surface = "#0f0f0f"
surface_hover = "#262626"
surface_active = "#262626"
surface_hover_strong = "#404040"
surface_raised = "#171717"
surface_raised_hover = "#262626"
surface_sunken = "#060606"
surface_input = "#171717"
surface_error = "#ff64671f"
border = "#262626"
border_input = "#333333"
border_focused = "#ebebeb40"
border_snapped = "#045ede"
text = "#f5f5f5"
text_muted = "#a1a1a1"
text_secondary = "#a1a1a1"
text_link = "#51a2ff"
text_warning = "#ff8904"
selection = "#1c398e"
button_primary = "#045ede"
button_primary_text = "#ffffff"
git_modified = "#ffb900"
git_added = "#00d492"
git_deleted = "#ff6467"
git_untracked = "#00d492"
git_conflict = "#ff6467"
status_quiet = "#737373"
status_working = "#ffb900"
status_blocked = "#ff6467"
status_done = "#00d492"
status_exited = "#404040"

[terminal]
foreground = "#f5f5f5"
background = "#030303"
cursor = "#f5f5f5"
selection = "#1c398e"
ansi = [
  "#1d1f21", "#cc6666", "#b5bd68", "#f0c674", "#81a2be", "#b294bb", "#8abeb7", "#c5c8c6",
  "#666666", "#d54e53", "#b9ca4a", "#e7c547", "#7aa6da", "#c397d8", "#70c0b1", "#eaeaea",
]
```
