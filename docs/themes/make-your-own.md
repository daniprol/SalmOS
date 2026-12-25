# Make your own theme

A theme is one JSON file in the folder `themes`. The easiest way is to copy a theme and change it.

## 1. Copy one

This takes Salmon and gives it a new id and name. It needs [jq](https://jqlang.org):

```bash
mkdir -p themes
jq '.[] | select(.id == "salmon") | .id = "ocean" | .name = "Ocean"' \
  crates/os-adapters/src/ui/assets/themes.json > themes/ocean.json
```

Without jq, open `themes.json` and copy one `{ ... }` block by hand.

## 2. Change some values

```json
"radius": 4,
"windowRadius": 6,
"wallpaper": {
  "kind": "Mesh",
  "colors": ["#bfe3f2", "#8ecae6", "#cdeae5", "#a9d6e5"]
},
```

And in `colors`:

```json
"button": "#e8f4fa",
"button_text": "#0b3a52",
"select": "#0a5f8a",
"icon_fill": "#1f7fb0",
```

## 3. Look at it

```bash
cargo run -- --theme ocean
```

![Files in the theme Ocean: blue icons, blue selection, a pale blue wallpaper](../images/ocean.png){ width="560" }

It is also at the end of **Settings**, under *Your own*. To see all widgets at once, open the app Showcase. SalmOS
reads the folder when it starts, so restart it after a change.

If a file has a mistake, the terminal says so and the theme is left out. It also warns you about colors
that are hard to read:

```text
theme ./themes/ocean.json: hard to read: dim on face has contrast 1.4, needs 4.5
```

A theme with the id of a built-in one replaces it.

## All fields

All of them are required, and other fields are ignored. Sizes are logical pixels: on most screens one of them is two or
more real pixels.

| Field | Values |
| :-- | :-- |
| `id`, `name` | `id` is for `--theme`, `name` for **Settings** |
| `look` | `Pixel` for hard pixels, `Smooth` for soft edges |
| `bodyFont`, `controlFont`, `titleFont` | Pixel letters: `Thin`, `Strong`, `Chunky`, `Cell`. Smooth letters: `Sans`, `SansBold`, `SansMono` |
| `lineH` | The height of a line of text |
| `bevel` | How the edge of a button is drawn: `Flat`, `Thick`, `Boxed` or `Drop` |
| `line`, `radius` | The thickness of outlines when `bevel` is `Flat`, and how round controls are |
| `frame`, `border`, `windowRadius` | `Line`, `Raised` or `Double`, its thickness, and how round windows are |
| `shadow` | The offset of a hard shadow. 0 for none |
| `softShadow` | `blur`, `y` and `opacity` in percent |
| `glass` | How solid windows are, in percent. 100 hides the wallpaper |
| `sheen` | White at the top of buttons, in percent |
| `title` | `h`: height. `fill`: `Solid` or `Stripes`. `center`. `tab`: only as wide as the title. `buttons`: `Raised`, `Outline`, `Plain` or `Dots`. `left` and `right`: pairs such as `["Close", "Cross"]` |
| `primary` | How the main button stands out: `Outline`, `Ring` or `Fill` |
| `check` | The mark in a checkbox, such as `Tick` or `Cross` |
| `wallpaper` | `kind`: `Solid`, `Dither`, `Gradient` or `Mesh`, and its `colors` |
| `scrollbar` | `w`: width. `dither` and `arrows`: `true` or `false` |
| `controlH`, `rowH`, `pad`, `gap` | The height of controls and of rows, the space at the edge, and between widgets |
| `colors` | 30 colors, each named after its job |

The colors that matter most: `face` and `text` for windows, `field` and `field_text` for inputs and
lists, `button` and `button_text`, `select` and `select_text` for the chosen row, `title` and
`title_text`, `agent` and `agent_text` for everything that comes from the agent. The whole list, with
comments, is in `crates/os-core/src/theme.rs`.
