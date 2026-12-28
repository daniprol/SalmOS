//! A theme is data: sizes, fonts, colours, and one [`Skin`] for each kind of box in each state.

mod ansi;
mod breeze;
mod contrast;
mod custom;
mod mac;
mod manga;
mod material;
mod parts;
mod pop;
pub(crate) mod readable;
mod shadcn;
mod sized;
mod upstream;
mod win95;
mod xfce;
mod xp;

pub use custom::from_json;
pub use parts::*;
pub use readable::{contrast, hard_to_read};
pub use sized::Sizes;

use serde::{Deserialize, Serialize};

use crate::skin::*;
use crate::text::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub id: String,
    pub family: Family,
    pub name: String,
    pub about: String,
    // letters
    pub body: Font,
    pub strong: Font,
    pub small: Font,
    pub heading: Font,
    pub title: Font,
    pub control: Font,
    pub mono: Font,
    pub line_h: f32,
    pub caps: bool,
    // sizes
    pub control_h: f32,
    pub row_h: f32,
    pub pad: f32,
    pub gap: f32,
    pub button_pad: f32,
    pub field_pad: f32,
    pub icon: f32,
    pub stroke: f32,
    pub title_h: f32,
    pub frame: f32,
    pub toolbar_h: f32,
    pub bar_h: f32,
    pub check: f32,
    pub scroll_w: f32,
    // colours
    pub text: Rgba,
    pub dim: Rgba,
    pub line: Rgba,
    pub accent: Rgba,
    pub link: Rgba,
    pub side: Fill,
    pub view: Fill,
    pub agent: Rgba,
    pub on_agent: Rgba,
    pub desk_text: Rgba,
    pub desk_shadow: Rgba,
    pub warn: Rgba,
    /// What is good, what needs a look soon, and what is wrong.
    pub tones: Tones,
    pub term: Terminal,
    // choices
    pub caption: Caption,
    pub title_center: bool,
    pub tabs: Tabs,
    pub icons: Icons,
    pub bar_style: Bar,
    pub wall: Wall,
    pub focus: Focus,
    pub blocks: bool,
    pub arrows: bool,
    // boxes
    pub window: Skin,
    pub window_off: Skin,
    pub titles: Vec<Skin>,
    pub title_off: Skin,
    pub min: States,
    pub close: States,
    pub toolbar: Skin,
    pub button: States,
    pub primary: States,
    pub tool: States,
    pub ghost: Skin,
    pub fix: Skin,
    pub field: States,
    pub list: Skin,
    pub head: Skin,
    pub check_box: States,
    pub radio: States,
    pub track: Skin,
    pub fill: Skin,
    pub thumb: States,
    pub progress: Skin,
    pub bar_fill: Skin,
    pub tab: States,
    pub tab_strip: Skin,
    pub page: Skin,
    pub group: Skin,
    pub select: Skin,
    /// The chosen row in a window that is not in front.
    pub select_off: Skin,
    /// Operators and other quiet buttons.
    pub second: Option<Skin>,
    pub hover: Skin,
    pub scroll: Skin,
    pub scroll_thumb: Skin,
    pub menu: Skin,
    pub menu_on: Skin,
    pub tip: Skin,
    pub bar: Skin,
    pub start: States,
    pub task: States,
    pub ask: States,
    pub tray: Skin,
    pub agent_box: Skin,
    pub chip: Skin,
    pub key: Skin,
    /// What the person wants larger or smaller than usual. See [`Theme::sized`].
    #[serde(skip)]
    pub sizes: Sizes,
}

/// Every built-in theme, in the order of the settings.
pub fn all() -> Vec<Theme> {
    vec![
        upstream::theme(),
        shadcn::theme(),
        mac::theme(),
        material::theme(),
        breeze::theme(),
        xfce::theme(),
        xp::theme(),
        win95::theme(),
        pop::theme(),
        manga::theme(),
        contrast::theme(),
    ]
}

const fn f(face: Face, size: f32) -> Font {
    font(face, size)
}
fn none() -> Skin {
    Skin::default()
}

/// The color for texts and charts, and a label with this ground and this ink.
const fn tone(color: u32, ground: u32, ink: u32) -> ToneLook {
    ToneLook { color: hex(color), ground: hex(ground), ink: hex(ink), line: CLEAR }
}

/// What every theme starts from. Each theme then says what is its own.
fn base() -> Theme {
    let ink = hex(0x18181b);
    Theme {
        id: String::new(),
        family: Family::Shadcn,
        name: String::new(),
        about: String::new(),
        body: f(Face::Inter, 13.),
        strong: f(Face::InterSemi, 13.),
        small: f(Face::Inter, 11.),
        heading: f(Face::InterSemi, 20.),
        title: f(Face::InterSemi, 13.),
        control: f(Face::InterMedium, 13.),
        mono: f(Face::JetBrains, 13.),
        line_h: 20.,
        caps: false,
        control_h: 28.,
        row_h: 28.,
        pad: 16.,
        gap: 12.,
        button_pad: 14.,
        field_pad: 10.,
        icon: 16.,
        stroke: 1.75,
        title_h: 36.,
        frame: 1.,
        toolbar_h: 44.,
        bar_h: 44.,
        check: 16.,
        scroll_w: 12.,
        text: ink,
        dim: hex(0x71717a),
        line: hex(0xe4e4e7),
        accent: hex(0x2563eb),
        link: hex(0x2563eb),
        side: Fill::None,
        view: WHITE.into(),
        agent: hex(0x7c3aed),
        on_agent: WHITE,
        desk_text: ink,
        desk_shadow: CLEAR,
        warn: hex(0xf59e0b),
        tones: Tones {
            good: tone(0x15803d, 0xdcfce7, 0x14532d),
            warning: tone(0xb45309, 0xfef3c7, 0x78350f),
            bad: tone(0xb91c1c, 0xfee2e2, 0x7f1d1d),
        },
        term: Terminal {
            back: hex(0x18181b),
            text: hex(0xf4f4f5),
            prompt: hex(0xa5b4fc),
            error: hex(0xfca5a5),
            dim: hex(0xa1a1aa),
            ansi: ansi::SHADCN,
        },
        caption: Caption::Glyphs,
        title_center: false,
        tabs: Tabs::Segmented,
        icons: Icons::Line,
        bar_style: Bar::Full,
        wall: Wall::Plain,
        focus: Focus::Ring { gap: 0., width: 2., color: hex(0x2563eb) },
        blocks: false,
        arrows: false,
        window: skin(WHITE, ink),
        window_off: skin(WHITE, ink),
        titles: vec![none().ink(ink)],
        title_off: none().ink(hex(0x71717a)),
        min: States::default(),
        close: States::default(),
        toolbar: none(),
        button: States::default(),
        primary: States::default(),
        tool: States::default(),
        ghost: none(),
        fix: none(),
        field: States::default(),
        list: none(),
        head: none(),
        check_box: States::default(),
        radio: States::default(),
        track: none(),
        fill: none(),
        thumb: States::default(),
        progress: none(),
        bar_fill: none(),
        tab: States::default(),
        tab_strip: none(),
        page: none(),
        group: none(),
        select: none(),
        select_off: none(),
        second: None,
        hover: none(),
        scroll: none(),
        scroll_thumb: none(),
        menu: none(),
        menu_on: none(),
        tip: none(),
        bar: none(),
        start: States::default(),
        task: States::default(),
        ask: States::default(),
        tray: none(),
        agent_box: none(),
        chip: none(),
        key: none(),
        sizes: Sizes::default(),
    }
}
