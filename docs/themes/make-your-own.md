# Make your own theme

A theme is one JSON file in the folder `themes`. It names a theme that it is like, and says only what is
different.

## 1. Write a file

Save this as `themes/ocean.json`:

```json
{
  "id": "ocean",
  "name": "Ocean",
  "like": "shadcn",

  "accent": "#0369a1",
  "link": "#0369a1",
  "text": "#0b2f42",
  "desk_text": "#ffffff",
  "wall": "waves",
  "side": { "solid": "#e3f2f9" },

  "select": { "fill": { "solid": "#0369a1" }, "ink": "#ffffff" },
  "primary": {
    "normal": { "fill": { "solid": "#0369a1" }, "radius": [16, 16, 16, 16] },
    "hover": { "fill": { "solid": "#075985" }, "radius": [16, 16, 16, 16] }
  },
  "check_box": { "on": { "fill": { "solid": "#0369a1" } } },
  "ask": { "normal": { "fill": { "solid": "#0369a1" }, "radius": [16, 16, 16, 16] } },
  "bar": { "fill": { "solid": "#e3f2f9" } }
}
```

!!! note "Where that folder is"
    In the repository it is `themes`. For an installed SalmOS it is `~/.local/share/salmos/themes`, or
    `%LOCALAPPDATA%\SalmOS\themes` on Windows. Make it if it is not there.

## 2. Look at it

```bash
cargo run -- --theme ocean
```

![Files, To-do and Calculator in the theme Ocean: blue buttons, a pale blue taskbar and waves](../images/ocean.png){ width="640" }

It is also at the end of **Settings**. To see all widgets at once, open the app Showcase. SalmOS reads the
folder when it starts, so restart it after a change.

If a file has a mistake, the terminal says so and the theme is left out. It also warns you about colors
that are hard to read:

```text
theme ./themes/ocean.json: there is no field window.radii
theme ./themes/ocean.json: hard to read: dim has contrast 1.4, needs 4.5
```

A theme with the id of a built-in one replaces it.

## Share a theme

Send the JSON file, or put it on the web and send the link, as with [an app](../apps/drawer.md#share-an-app).

To add one from somebody else, open **Settings**, **Appearance** and press **Add a theme from a link or file**. You see a
picture of it first. **Add and use** keeps it, and **Remove** in the settings takes it away again.

A theme runs nothing, but it draws the questions of SalmOS too. So SalmOS refuses a shared theme that could hide one:

- texts that are hard to read, and see-through colors under or in a text,
- letters, buttons and spaces that are much smaller or larger than in the theme that it is like,
- `gloss`, and a `like` that is not a built-in theme.

Files that you put into the folder `themes` yourself only get a warning. Added themes are in the same folder, as
`shared-<id>.json`.

## The fields

`id`, `name` and `like` are required. `like` is the id of any built-in theme. All others keep the value of
that theme when they are missing. Sizes are logical pixels: on a sharp screen one of them is two or
more real pixels. A color is `"#0369a1"`, or `"#0369a180"` for one that lets half of the ground through.

| Fields | Values |
| :-- | :-- |
| `text`, `dim`, `line`, `accent`, `link` | Colors of texts, thin lines and whatever stands out |
| `agent`, `on_agent`, `warn` | The color of the agent, texts on it, and errors |
| `tones` | What is `good`, a `warning` or `bad`. Each has a `color` for texts and charts, and for a label its `ground`, `ink` and `line`. Give all four |
| `desk_text`, `desk_shadow` | The names of the icons on the desktop |
| `side`, `view` | What is behind a list at the side, and behind a page. A fill, see below |
| `term` | The colors `back`, `text`, `prompt`, `error` and `dim` of a terminal, and `ansi`: the sixteen that programs ask for by number |
| `body`, `strong`, `small`, `heading`, `title`, `control`, `mono` | Letters: `{ "size": 14 }` |
| `caps` | `true` for capitals on buttons |
| `line_h`, `control_h`, `row_h`, `title_h`, `toolbar_h`, `bar_h` | The heights of a line of text, a button, a row, and the bars |
| `pad`, `gap`, `button_pad`, `field_pad`, `frame` | Space at the edge of a window, between widgets, in buttons and in fields, and the frame of a window |
| `icon`, `stroke`, `check`, `scroll_w` | The size of small icons and their lines, of a checkbox, and of a scroll bar |
| `icons` | `pebble`, `line`, `flat`, `soft`, `gloss`, `squircle`, `tonal`, `pixel`, `inked`, `manga`, `contrast` |
| `wall` | `river`, `grid`, `ridges`, `sheets`, `facets`, `waves`, `meadow`, `plain`, `dots`, `speed`, `black` |
| `bar_style` | `full` or `floating` at the bottom, `top`, or `dock` |
| `tabs` | `segmented`, `underline` or `sheet` |
| `caption`, `title_center` | `lights` on the left or `glyphs` on the right, and whether the title is in the middle |

### Boxes

Everything that has a ground or a border is a box, and has these fields:

| Field | |
| :-- | :-- |
| `fill` | `{ "solid": "#ffffff" }`, or a gradient from top to bottom: `{ "down": [[0, "#ffffff"], [1, "#e0e0e0"]] }`. `across` and `diagonal` work in the same way |
| `ink` | The color of the text on it |
| `radius` | How round the four corners are: `[8, 8, 8, 8]` |
| `border` | The width and the fill of the line around it: `[1, { "solid": "#e4e4e7" }]` |
| `shadows` | A list of `{ "x": 0, "y": 4, "blur": 12, "spread": 0, "color": "#00000030" }` |

These are boxes: `window`, `window_off` and `title_off` when it is not in front, `toolbar`, `ghost`, `fix`, `list`, `head`,
`track`, `fill`, `progress`, `bar_fill`, `tab_strip`, `page`, `group`, `select`, `select_off`, `hover`, `scroll`, `scroll_thumb`, `menu`,
`menu_on`, `tip`, `bar`, `tray`, `agent_box`, `chip` and `key`.

These have a box for each state, `normal`, `hover`, `down`, `off` and `on`: `button`, `primary`, `tool`,
`field`, `check_box`, `radio`, `thumb`, `tab`, `min`, `close`, `start`, `task` and `ask`.

The whole list with its comments is in `crates/os-look/src/theme/mod.rs`, and each built-in theme is a file
next to it.
