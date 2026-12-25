# SalmOS UI contract: widgets and Theme

For the build thread. This is the part `os-core/src/ui.rs` freezes. Every field below was tested by drawing all 17 themes with one drawer that never checks which theme it is.

Status: settled on the design side. Dani has not reviewed the looks yet, so expect values in `themes.json` to change, not fields. Adding a theme later never touches this contract; adding a widget does.

## 1. Widgets

12 come from the V1 spec, 8 are new, and 2 can only be created by the OS.
Every field marked `?` is optional and has the default shown, so an LLM can leave it out.

### From the spec

| Widget | Fields | Change from the spec |
| :-- | :-- | :-- |
| Window | id, title, x, y, w, h, children, modal?=false | `modal` added: dialogs dim everything behind them |
| Row | gap?=theme, children | none |
| Column | gap?=theme, children | none |
| SplitPane | ratio, left, right | none |
| Text | content, style?=Normal | style is `Normal, Heading, Dim, Mono, Error` |
| Button | id, label, kind?=Normal, disabled?=false | `ghost: bool` becomes `kind: Normal, Primary, Ghost, Fix`. The Lua DSL still accepts `ghost = true` |
| Input | id, value, placeholder?="", rows?=1 | `rows` > 1 makes it a multi-line editor (Notes needs one) |
| Checkbox | id, label, checked | none |
| List | id, items, selected_index? | none |
| Table | id, headers, rows, selected_index? | `selected_index` added: the file manager selects rows |
| Progress | value, max | none |
| BitmapBox | w, h, pixels | none |

### New

| Widget | Fields | Why a desktop needs it |
| :-- | :-- | :-- |
| Menu | id, label, items | The OS bar and every app menu. A Row of Menus is a menu bar. The item `"-"` is a divider |
| Select | id, options, selected_index | Drop-down for the theme picker and for web comboboxes |
| Radio | id, options, selected_index | Pick one of a few, all visible |
| Tabs | id, labels, selected_index, children | Settings and browser. `children` is only the open page |
| Group | label, children | The labelled frame that organises any 90s dialog |
| Scroll | id, follow, children | Logs, long notes, web pages. With `follow` it starts at the end |
| Terminal | id, lines, prompt, value, busy, fix | Output and typing in one place. The OS sets `fix` to show its button behind the last output |
| Icon | id, name, label | Desktop and file icons. `name` comes from a fixed set, so no pixels in the tree |
| Separator | none | Thin rule between sections |

Icon names: `folder, file, notes, terminal, globe, gear, trash, computer, agent, info, warning, question`.

### OS only

| Node | Fields | Rule |
| :-- | :-- | :-- |
| MagicBar | value, hint, busy | The engine adds it as the last child of every app Window, focused or not, so content never jumps when focus moves. Never on dialogs |
| Permission | id, actor, action, detail | Drawn by the OS above everything, over a dimmed desktop |

The Lua DSL must not expose these two, and `patch_window` must reject a tree that contains them. Otherwise an app or an agent could fake a permission prompt.

### Considered and left out

Slider and Spinner (nothing in V1 uses them), Tree (List plus navigation covers files), Toolbar and StatusBar (a Row does it), Dialog (Window with `modal`), Tooltip.

## 2. Rust shape

```rust
pub enum TextStyle  { Normal, Heading, Dim, Mono, Error }
pub enum ButtonKind { Normal, Primary, Ghost, Fix }

pub struct Theme {
    pub id: String,
    pub name: String,
    pub look: Look,                // Pixel or Smooth: how corners, letters, marks and icons are rendered
    pub colors: Colors,            // 31 named roles, 0x00RRGGBB
    // type
    pub body_font: Font,           // Text, List, Table, Input
    pub control_font: Font,        // Button, Menu, Tabs, labels
    pub title_font: Font,
    pub line_h: u8,                // height of one text line
    // edges
    pub bevel: Bevel,              // how one raised or sunken box is drawn
    pub line: u8,                  // outline thickness when bevel is Flat
    pub radius: u8,                // cut corners on controls
    // windows
    pub frame: Frame,
    pub border: u8,                // window frame thickness
    pub window_radius: u8,
    pub shadow: u8,                // hard drop shadow offset, 0 for none
    pub soft_shadow: SoftShadow,   // blurred shadow in colors.dark, opacity 0 for none
    pub glass: u8,                 // percent opacity of face, menu and title over the wallpaper, 100 is solid
    pub sheen: u8,                 // percent of white added at the top of raised controls, fading to 0
    pub title: TitleBar,
    // details
    pub primary: Primary,
    pub check: Glyph,
    pub wallpaper: Wallpaper,
    pub scrollbar: ScrollBar,
    // spacing in pixels
    pub control_h: u8,
    pub row_h: u8,
    pub pad: u8,
    pub gap: u8,
}

pub enum Look    { Pixel, Smooth }
pub enum Font    { Thin, Strong, Chunky, Cell, Sans, SansBold, SansMono }
pub enum Bevel   { Flat, Thick, Boxed, Drop }
pub enum Frame   { Line, Raised, Double }
pub enum Primary { Outline, Ring, Fill }
pub enum Glyph   { Blank, Cross, Tick, Dash, Low, Square, Nested, Shade, Dot, Up, Down }

pub struct TitleBar {
    pub h: u8,
    pub fill: TitleFill,           // Solid or Stripes
    pub center: bool,
    pub tab: bool,                 // BeOS: only as wide as the title, sits above the frame
    pub buttons: TitleButtons,     // Raised, Outline, Plain or Dots
    pub left:  Vec<(WindowAction, Glyph)>,
    pub right: Vec<(WindowAction, Glyph)>,
}
pub enum WindowAction { Close, Minimize, Zoom }
pub struct SoftShadow { pub blur: u8, pub y: u8, pub opacity: u8 }
pub struct Wallpaper { pub kind: WallpaperKind, pub colors: Vec<Color> }
pub enum WallpaperKind { Solid, Dither, Gradient, Mesh }
pub struct ScrollBar { pub w: u8, pub dither: bool, pub arrows: bool }
```

`Colors` roles: `desktop desktop_alt desktop_text face text dim field field_text button button_text menu menu_text select select_text title title_text title_alt title_off title_off_text frame hilite light shadow dark agent agent_text warn warn_text icon_ink icon_paper icon_fill`.

Hover, press, focus, scroll offset and the open menu are local renderer state. They are not in the UiNode tree and never go over the network.

## 3. Files

| File | What it is |
| :-- | :-- |
| `themes.json` | Exact values for all 17 themes. `era` and `family` are only for the picker. Field names are camelCase versions of the struct above |
| `fonts.json` | Two 8x8 faces, characters 0x20 to 0xFF, 8 bytes per glyph as hex, top row first, high bit leftmost. `left_and_advance` gives `[first ink column, advance]` per glyph for each Font. The last row above the baseline is row 6. `sans` has the size, file and advance widths of the three outline fonts, so layout needs no rasteriser |
| `fonts/*.ttf` | Inter 400 and 600 and JetBrains Mono 400, Latin subset, about 60 KB each. SIL Open Font License; ship the two licence files with them |
| `icons.json` | The 12 icons (16x16) and the title bar and check marks (7x7) as pixel rows, and the same set as polylines under `smooth` |
| `FONT-NOTICE.txt` | Licence text that must ship with the thin face |
| `reference/layout.js` | Size and placement rules for every widget. Port to `layout.rs` |
| `reference/pixels.js` | The drawing surface: rectangles, round corners, shadows, glass, text, strokes, wallpaper. The only file that knows about Pixel and Smooth rendering and about scale |
| `reference/draw.js` | The shared drawer, one function per widget |
| `reference/smooth.js` | The five widgets Smooth themes shape differently (Checkbox, Radio, Progress, Tabs, Group) |
| `reference/icons.js` | The 12 icons (16x16) and the small title bar and check marks (7x7) |
| `reference/scene.js` | Sample desktop as model, view, update, plus hit testing |

The reference is JavaScript because the gallery page runs it. Colours are already `0x00RRGGBB`. Where this text and the reference differ, follow the reference.

## 4. Drawing rules worth knowing

- Fonts. `Thin` and `Chunky` are the two faces, spaced by ink width plus 1 pixel (space is 4). `Strong` is `Thin` drawn twice, 1 pixel apart. `Cell` is `Chunky` at a fixed 8 pixels. Text style `Mono` is `Thin` at a fixed 6 pixels. `Heading` is `Strong` at double size.
- Bevel. `Flat` is an outline in `frame`. `Thick` is two rings: `hilite`/`dark` outside, `light`/`shadow` inside. `Boxed` is a `dark` outline with one `hilite`/`shadow` ring inside. `Drop` is a flat fill with a 2 pixel `dark` shadow. Sunken boxes swap the light and dark sides.
- Layout. Input, List, Table, Progress, Tabs, Group, Scroll, Separator, SplitPane and Text take the full width; everything else keeps its natural width. List, Table, Scroll, SplitPane and multi-line Input absorb spare height, or shrink when space is short.
- A Row whose first child is a Menu is a menu bar: it sits flush under the title. A MagicBar sits flush at the bottom.
- Agent parts keep their shape in every theme: Ghost is dotted with a `Tab` cap, Fix is a filled badge, MagicBar has a 2 pixel `agent` line and a spark, Permission has a diagonal hazard band in `warn`/`warn_text`. Never rely on colour alone, because Classic Mac has none.
- Permission dims the whole desktop by blacking out every second pixel. Deny is the Primary button and has the focus.
- Undo must skip states where a permission prompt was open, or undoing a delete reopens the prompt.
- Every text and background pair in `themes.json` reaches 4.5:1. `reference/themes.mjs` checks this; port it as a unit test so new themes are checked too.
- Everything is laid out in whole logical pixels, then drawn at screen resolution. `Pixels` takes the scale: a whole number for Pixel themes; Smooth themes also accept fractions if you want them.
- `reference/themes.mjs` is where the values are edited; it writes `themes.json`. In Rust, load `themes.json` with `include_str!` rather than writing a function per theme.

## 5. Smooth themes

- Corners, strokes and circles are antialiased from the distance to the shape's edge. No path library is needed.
- Letters are the only part that needs a rasteriser. `fontdue` fits and can sit behind the `gui` feature. Cache masks by font, size, character and quarter-pixel offset, as `sansMask` does.
- Outlines are about two thirds of a logical pixel, never less than one screen pixel.
- Glass mixes the colour with the wallpaper at the same position, not with the windows behind. It costs nothing extra per frame.
- Compute the wallpaper once per size and theme. Mesh colours are worked out every 8 pixels and blended between.
- The permission window is always solid, even in a glass theme.
- Text contrast also has to hold on glass over every wallpaper colour. `reference/themes.mjs` checks that too.
