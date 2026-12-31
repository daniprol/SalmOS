//! Boxes in, pixels out. The look of every widget is in `os_look`; here is what it shows, and in
//! which state.
//!
//! - [`window`], [`containers`]: frames, grounds, and what holds other widgets.
//! - [`outlines`]: the outlines around what an agent changed.
//! - [`marks`]: what an agent did.
//! - [`words`]: texts and links.
//! - [`controls`], [`inputs`], [`rows`], [`feed`], [`terminal`], [`chat_log`]: what a person uses.
//! - [`composing`]: the letters that an input method, such as one for Japanese, has not finished.
//! - [`bar`], [`agent_box`], [`notices`]: what only the OS shows.
//! - [`shortcuts`]: the window switcher, and the keys of the shortcuts.
//! - [`holding`]: files from the computer around SalmOS, while the person holds them.
//! - [`overlay`]: what is on top: menus, tips, and the stripes of the permission question.

mod agent_box;
mod bar;
mod chat_log;
mod composing;
mod containers;
mod controls;
mod diff;
mod document;
mod feed;
mod holding;
mod inputs;
mod marks;
mod notices;
mod outlines;
mod overlay;
mod photo;
mod rows;
mod sheet;
mod shortcuts;
mod steps;
mod terminal;
mod window;
mod words;

pub use self::document::{edges, ink_of};

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub use containers::status_letters;
pub use controls::progress_share;
use os_core::{
    Desktop, IconName, OsError, Outlined, PictureFit, TextAlign, TextStyle, UiNode, WindowMarks, tr,
};
use os_look::skin::{BLACK, Rgba};
use os_look::theme::{State, Wall};
use os_look::widgets::preview;
use os_look::{Canvas, Theme, Ui};
use photo::Photo;
pub use photo::picture_place;
use vello_cpu::Pixmap;

use super::layout::{
    ALLOW, ALWAYS, CarriedPart, DENY, MarkBox, Parts, Placed, ScreenLayout, Strip, Surface,
    layout_desktop, tone_look,
};
use super::rect::Rect;
use super::themes::Themes;
use super::view_state::{DESKTOP, ViewState, WidgetKey};

/// The pictures of themes, by id and width. Another theme can get the id of a removed one, so each has its
/// theme with it, and the title in the language that it was drawn in.
type Previews = HashMap<(String, i32), (Arc<Theme>, &'static str, Arc<Pixmap>)>;

/// Paper as large as the screen, and the pictures on it that stay the same.
pub struct Sheet {
    pub canvas: Canvas,
    wall: Option<(Wall, Arc<Pixmap>)>,
    previews: Previews,
    photos: Vec<Photo>,
    /// Where the person types, so that the window can say it to an input method.
    pub caret: Option<Rect>,
}

impl Sheet {
    /// `width` by `height` logical pixels, with `scale` screen pixels for each.
    pub fn new(width: i32, height: i32, scale: f32) -> Self {
        let canvas = Canvas::new(width as f32, height as f32, scale);
        Sheet { canvas, wall: None, previews: HashMap::new(), photos: Vec::new(), caret: None }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.canvas.w as i32, self.canvas.h as i32)
    }

    /// Red, green, blue and alpha of every screen pixel, row by row. Nothing is transparent.
    pub fn pixels(&self) -> &[u8] {
        self.canvas.pix.data_as_u8_slice()
    }

    /// The width in screen pixels.
    pub fn row(&self) -> usize {
        usize::from(self.canvas.pix.width())
    }

    pub fn to_png(&self) -> Result<Vec<u8>, OsError> {
        let colors: Vec<u8> =
            self.pixels().as_chunks::<4>().0.iter().flat_map(|it| [it[0], it[1], it[2]]).collect();
        let mut file = Vec::new();
        let (width, height) = (self.canvas.pix.width(), self.canvas.pix.height());
        let mut encoder = png::Encoder::new(&mut file, width.into(), height.into());
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&colors))
            .map_err(|error| OsError::Screen(error.to_string()))?;
        Ok(file)
    }

    /// Where the last [`paint`] changed the picture: left, top, right and bottom in screen pixels.
    pub fn changed_parts(&self) -> impl Iterator<Item = [usize; 4]> {
        self.canvas.changed_parts()
    }

    fn wallpaper(&mut self, theme: &Theme) -> Arc<Pixmap> {
        let Canvas { w, h, scale, .. } = self.canvas;
        let known = self.wall.take().filter(|(wall, _)| *wall == theme.wall);
        let (_, picture) = self.wall.insert(known.unwrap_or_else(|| {
            let mut canvas = Canvas::new(w, h, scale);
            canvas.begin();
            Ui { canvas: &mut canvas, theme, front: true }.wallpaper();
            canvas.finish();
            // What is known to be opaque is faster to draw.
            canvas.pix.recompute_may_have_transparency();
            (theme.wall, Arc::new(canvas.pix))
        }));
        picture.clone()
    }

    fn add_previews(&mut self, layout: &ScreenLayout, themes: &Themes) {
        for placed in layout.windows.iter().flatten() {
            let UiNode::Preview { theme, .. } = &*placed.node else { continue };
            let Some(other) = themes.get(theme) else { continue };
            let (picture, _) = super::layout::preview::preview_parts(placed.rect);
            let key = (theme.clone(), picture.w);
            let scale = self.canvas.scale;
            let title = tr("Notes");
            let is_known = |(known, words, _): &(Arc<Theme>, &str, Arc<Pixmap>)| {
                Arc::ptr_eq(known, &other) && *words == title
            };
            if !self.previews.get(&key).is_some_and(is_known) {
                let size = (picture.w as f32, picture.h as f32);
                let drawn = preview(&other, [title, tr("Done")], size, scale);
                self.previews.insert(key, (other, title, drawn));
            }
        }
    }
}

/// Makes the sheet show this desktop. Only what is different from the last time gets drawn.
pub fn paint(desktop: &Desktop, themes: &Themes, view: &ViewState, sheet: &mut Sheet) {
    let theme = &*themes.of(desktop);
    let (width, height) = sheet.size();
    let layout = layout_desktop(desktop, theme, view, width, height);
    sheet.add_previews(&layout, themes);
    photo::prepare(&mut sheet.photos, &layout, &sheet.canvas);
    let wallpaper = sheet.wallpaper(theme);
    let Sheet { canvas, previews, photos, caret, .. } = sheet;
    let screen = os_look::canvas::rect(0.0, 0.0, canvas.w, canvas.h);
    canvas.draw_changes(|canvas| {
        canvas.stamp(screen, &wallpaper, false);
        let ui = Ui { canvas, theme, front: true };
        let (news, outlined) = (&desktop.news, &desktop.outlined);
        let marks = Marked { words: &desktop.marks, boxes: &layout.marks };
        let mut painter =
            Painter { ui, view, previews, photos, news, outlined, marks, caret: None };
        painter.layout(&layout);
        painter.composing(&layout);
        *caret = painter.caret;
    });
}

/// What every function here needs: the paper, the theme, and what the person does.
struct Painter<'a> {
    ui: Ui<'a>,
    view: &'a ViewState,
    previews: &'a Previews,
    photos: &'a [Photo],
    /// See [`Desktop::news`].
    news: &'a BTreeMap<String, usize>,
    /// See [`Desktop::outlined`].
    outlined: &'a BTreeMap<String, Outlined>,
    marks: Marked<'a>,
    /// Where the person types.
    caret: Option<Rect>,
}

/// What agents did in the windows.
#[derive(Clone, Copy)]
struct Marked<'a> {
    /// See [`Desktop::marks`].
    words: &'a BTreeMap<String, WindowMarks>,
    boxes: &'a [MarkBox<'a>],
}

impl Painter<'_> {
    fn layout(&mut self, layout: &ScreenLayout) {
        self.boxes(&layout.icons);
        for boxes in &layout.windows {
            let Some(frame) = boxes.first() else { continue };
            if matches!(&*frame.node, UiNode::Window { modal: true, .. }) {
                self.dim(layout);
            }
            self.ui.front = layout.focused == Some(frame.window);
            self.window(boxes, layout.icon_of(frame.window));
            self.agent_marks(layout, frame);
        }
        self.ui.front = true;
        self.boxes(&layout.bar);
        self.boxes(&layout.dock);
        self.boxes(&layout.notices);
        self.boxes(&layout.agent_box);
        if !layout.permission.is_empty() {
            self.dim(layout);
            let view = with_answer_focused(self.view, layout);
            let Painter { ui, previews, news, outlined, marks, .. } = self;
            let ui = Ui { canvas: &mut *ui.canvas, theme: ui.theme, front: true };
            let (view, photos, marks, caret) = (&view, &[], *marks, None);
            let mut painter = Painter { ui, view, previews, photos, news, outlined, marks, caret };
            painter.window(&layout.permission, IconName::Agent);
            painter.hazard_band(&layout.permission);
            self.caret = None;
        }
        if let Some(switcher) = &layout.switcher {
            self.switcher(switcher);
        }
        if let Some(list) = &layout.shortcut_list {
            self.dim(layout);
            self.shortcut_list(list);
        }
        if let Some(popup) = &layout.popup {
            self.popup(popup);
        }
        match &layout.carried {
            Some(CarriedPart::Icon(icon)) => self.widget(icon),
            Some(CarriedPart::Rows { rect, label, count }) => {
                self.ui.cargo((*rect).into(), label, *count);
            }
            None => {}
        }
        if let Some(tooltip) = &layout.tooltip {
            self.ui.tip(tooltip.rect.into(), &tooltip.text);
        }
        if let Some(held) = &self.view.held {
            self.held(held, layout);
        }
    }

    /// What is behind can't be used now.
    fn dim(&mut self, layout: &ScreenLayout) {
        let screen = Rect::new(0, 0, layout.width, layout.height);
        self.ui.canvas.rect(screen.into(), BLACK.alpha(28));
    }

    fn boxes(&mut self, boxes: &[Placed]) {
        for placed in boxes {
            // Shadows and rings go a little beyond the box.
            let around = placed.rect.inset(-6);
            let shown = around.intersect(placed.clip);
            if shown.w == 0 || shown.h == 0 {
                continue;
            }
            let is_cut = shown != around;
            if is_cut {
                self.ui.canvas.clip(placed.clip.into(), [0.0; 4]);
            }
            self.widget(placed);
            if let (Some(id), Some(pointed)) = (placed.id(), &self.view.pointed)
                && pointed.is(placed.window, id)
            {
                let ring = placed.rect.inset(-3).into();
                self.ui.canvas.dashed(ring, 6.0, 2.0, [6.0, 4.0], self.ui.theme.agent);
            }
            if is_cut {
                self.ui.canvas.unclip();
            }
        }
    }

    fn widget(&mut self, placed: &Placed) {
        match (&*placed.node, &placed.parts) {
            (_, Parts::MenuBar) => self.bar_ground(placed),
            // It is drawn together with the title.
            (_, Parts::TitleMark(_)) => {}
            (_, Parts::Page) => self.ui.page(placed.rect.into()),
            (_, Parts::Around) => self.ui.around_picture(placed.rect.into()),
            (UiNode::Row { .. }, Parts::Strip(Strip::Tools)) => self.ui.toolbar(placed.rect.into()),
            (UiNode::Row { .. }, Parts::Dock) => self.ui.dock(placed.rect.into()),
            (node, Parts::Dock) => self.dock_icon(placed, node),
            (UiNode::Menu { label, .. }, Parts::Start) => self.start(placed, label),
            (UiNode::Text { content, .. }, Parts::Strip(_)) => self.status(placed, content),
            (UiNode::Text { content, .. }, Parts::Front) => self.front_title(placed, content),
            (UiNode::SplitPane { .. }, Parts::Split(part)) => self.split_pane(placed, part),
            (UiNode::Group { label, .. }, _) => self.ui.group(placed.rect.into(), label),
            (UiNode::Scroll { .. }, Parts::Scroll(area)) => self.scroll(placed, area),
            (UiNode::Tabs { labels, selected_index, .. }, Parts::Tabs(part)) => {
                self.tabs(placed, part, labels, *selected_index);
            }
            (UiNode::Column { .. }, Parts::AgentBox(part)) => self.agent_box(placed, part),

            (UiNode::Text { content, style, tone, .. }, Parts::Fragments(pieces)) => {
                self.fragments(placed, pieces, content, (*style, *tone));
            }
            (UiNode::Text { content, .. }, Parts::Clock) => {
                self.ui.clock(placed.rect.into(), content);
            }
            (UiNode::Text { content, style: TextStyle::Badge, tone, align }, _) => {
                let look = tone_look(*tone, self.ui.theme);
                let align = if *align == TextAlign::Right { 1.0 } else { 0.0 };
                self.label_in(placed.rect, content, look.as_ref(), align);
            }
            (UiNode::Text { content, style, align, tone }, Parts::Lines(lines)) => {
                self.text(placed, lines, content, (*style, *tone), *align);
            }
            (UiNode::Link { label, style, .. }, Parts::Fragments(pieces)) => {
                self.link(placed, pieces, label, *style);
            }
            (UiNode::Icon { name, label, .. }, _) => self.icon(placed, *name, label),
            (UiNode::Progress { value, max, tone }, _) => {
                self.progress(placed, progress_share(*value, *max), *tone);
            }
            (UiNode::Chart { .. }, _) => self.chart(placed),
            (UiNode::Diff { .. }, Parts::Diff(part)) => self.diff(placed, part),
            (UiNode::Separator, _) => {
                let line = placed.rect;
                self.ui.rule(line.x as f32, (line.y + line.h / 2) as f32, line.w as f32);
            }
            (UiNode::BitmapBox { w, pixels, fit: PictureFit::None, .. }, _) => {
                self.bitmap(placed.rect, *w, pixels);
            }
            (UiNode::BitmapBox { .. }, _) => self.photo(placed),
            (UiNode::Preview { theme, label, selected, .. }, _) => {
                self.preview(placed, theme, label, *selected);
            }

            (UiNode::Button { .. }, Parts::Notice(part)) => self.notice(placed, part),
            (UiNode::Button { .. }, _) if placed.window == DESKTOP => self.box_button(placed),
            (UiNode::Button { .. }, _) if placed.window.is_empty() => self.bar_button(placed),
            (UiNode::Button { .. }, _) => self.button(placed),
            (UiNode::Checkbox { label, checked, .. }, _) => {
                self.checkbox(placed, label, *checked);
            }
            (UiNode::Radio { options, selected_index, .. }, Parts::Options(boxes)) => {
                self.radio(placed, boxes, options, *selected_index);
            }
            (UiNode::Select { options, selected_index, .. }, _) => {
                let chosen = options.get(*selected_index).map_or("", String::as_str);
                self.select(placed, chosen);
            }
            (UiNode::DateInput { value, placeholder, .. }, _) => {
                self.date_field(placed, value, placeholder);
            }
            (UiNode::Slider { .. }, Parts::Slider(part)) => self.slider(placed, part),
            (UiNode::Menu { label, .. }, _) => self.menu(placed, label),
            (UiNode::Input { placeholder, plain, .. }, Parts::TextArea(area)) => {
                self.input(placed, area, placeholder, *plain);
            }
            (UiNode::List { .. }, Parts::Rows(part)) => {
                self.list(placed, part);
            }
            (UiNode::Table { .. }, Parts::Rows(part)) => self.table(placed, part),
            (UiNode::Steps { items, selected_index, .. }, Parts::Rows(part)) => {
                self.steps(placed, part, items, *selected_index);
            }
            (UiNode::Feed { .. }, Parts::Feed(part)) => self.feed(placed, part),
            (UiNode::Document { .. }, Parts::Document(part)) => self.document(placed, part),
            (UiNode::Terminal { .. }, Parts::Terminal(part)) => self.terminal(placed, part),
            (UiNode::ChatLog { lines, .. }, Parts::ChatLog(part)) => {
                self.chat_log(placed, part, lines);
            }
            _ => {}
        }
    }

    fn is_focused(&self, placed: &Placed) -> bool {
        placed.id().is_some_and(|id| self.view.is_focused(placed.window, id))
    }

    fn is_hovered(&self, placed: &Placed) -> bool {
        placed.id().is_some_and(|id| self.view.is_hovered(placed.window, id))
    }

    fn is_open(&self, placed: &Placed) -> bool {
        placed.id().is_some_and(|id| self.view.is_open(placed.window, id))
    }

    fn state(&self, placed: &Placed, disabled: bool, active: bool) -> State {
        let is_pressed = placed.id().is_some_and(|id| self.view.is_pressed(placed.window, id));
        if disabled {
            State::Off
        } else if is_pressed {
            State::Down
        } else if active {
            State::On
        } else if self.is_hovered(placed) {
            State::Hover
        } else {
            State::Normal
        }
    }

    /// The color of plain text on a surface.
    fn ink(&self, placed: &Placed) -> Rgba {
        let theme = self.ui.theme;
        match placed.surface {
            Surface::Desktop => theme.desk_text,
            Surface::MenuBar => theme.bar.ink,
            Surface::Said => theme.said().ink,
            Surface::Card => theme.question().ink,
            _ if placed.window == DESKTOP => theme.agent_box.ink,
            _ => theme.text,
        }
    }

    fn dim_ink(&self, placed: &Placed) -> Rgba {
        match placed.surface {
            Surface::Side => self.ui.theme.side_ink(),
            Surface::MenuBar | Surface::Desktop => self.ink(placed),
            Surface::Card => self.ink(placed).alpha(75),
            _ => self.ui.theme.dim,
        }
    }
}

/// While a question is open, the keyboard is on one of its answers: on Deny, until the person
/// moves it.
fn with_answer_focused(view: &ViewState, layout: &ScreenLayout) -> ViewState {
    let question = layout.permission.first().map_or("", |frame| frame.window);
    let mut view = view.clone();
    if !view.is_focused(question, ALLOW) && !view.is_focused(question, ALWAYS) {
        view.focus = Some(WidgetKey::new(question, DENY));
    }
    view
}
