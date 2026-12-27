//! The screen as text: the real boxes from the layout, drawn with characters. It lets an agent
//! or a test see where things are without looking at pixels.

mod document;
mod feed;

use document::draw_document;
use feed::draw_feed;
use os_core::ui::StepItem;
use os_core::{ButtonKind, DiffKind, UiNode};
use os_look::widgets::Act;

use super::draw::progress_share;
use super::icons::icon_name;
use super::layout::diff::{DiffCell, RowContent};
use super::layout::{
    Parts, Placed, Popup, RowsPart, ScreenLayout, ScrollArea, WindowPart, chart_of,
};
use super::rect::Rect;

/// The size of one character in screen pixels.
const CELL_W: i32 = 7;
const CELL_H: i32 = 16;

pub fn ascii(layout: &ScreenLayout) -> String {
    let mut grid = Grid::new(layout.width, layout.height);
    layout.icons.iter().for_each(|placed| draw_widget(&mut grid, placed));
    for boxes in &layout.windows {
        draw_window(&mut grid, boxes, layout.focused);
    }
    layout.suggestion.iter().for_each(|placed| draw_widget(&mut grid, placed));
    layout.bar.iter().for_each(|placed| draw_widget(&mut grid, placed));
    layout.dock.iter().for_each(|placed| draw_widget(&mut grid, placed));
    layout.notices.iter().for_each(|placed| draw_widget(&mut grid, placed));
    layout.agent_box.iter().for_each(|placed| draw_widget(&mut grid, placed));
    draw_window(&mut grid, &layout.permission, None);
    if let Some(popup) = &layout.popup {
        draw_popup(&mut grid, popup);
    }
    grid.into_text()
}

/// Characters on a grid. All positions are in screen pixels.
struct Grid {
    columns: i32,
    cells: Vec<Vec<char>>,
    clip: Rect,
}

impl Grid {
    fn new(width: i32, height: i32) -> Self {
        let (columns, rows) = ((width + CELL_W - 1) / CELL_W, (height + CELL_H - 1) / CELL_H);
        Grid {
            columns,
            cells: vec![vec![' '; columns as usize]; rows as usize],
            clip: Rect::new(0, 0, width, height),
        }
    }

    fn into_text(self) -> String {
        let lines = self.cells.into_iter().map(|row| {
            let line: String = row.into_iter().collect();
            line.trim_end().to_string() + "\n"
        });
        lines.collect()
    }

    /// Sets the cell in this column and row, if any part of it is inside the clip.
    fn put(&mut self, column: i32, row: i32, ch: char) {
        let clip = self.clip;
        if clip.w == 0 || clip.h == 0 {
            return;
        }
        let inside = column >= clip.x.div_euclid(CELL_W)
            && column <= (clip.right() - 1).div_euclid(CELL_W)
            && row >= clip.y.div_euclid(CELL_H)
            && row <= (clip.bottom() - 1).div_euclid(CELL_H);
        if inside
            && (0..self.columns).contains(&column)
            && let Some(line) = usize::try_from(row).ok().and_then(|row| self.cells.get_mut(row))
        {
            line[column as usize] = ch;
        }
    }

    /// Text with the middle of its letters at `y`.
    fn text(&mut self, x: i32, y: i32, text: &str) {
        let row = y.div_euclid(CELL_H);
        for (ch, column) in text.chars().zip(x.div_euclid(CELL_W)..self.columns) {
            self.put(column, row, if ch.is_control() { ' ' } else { ch });
        }
    }

    /// Text in the middle row of a box, between two characters at its ends.
    fn field(&mut self, rect: Rect, left: char, text: &str, filler: char, right: char) {
        let room = (columns_of(rect).count() as i32 - 2).max(0) as usize;
        let padding = std::iter::repeat_n(filler, room.saturating_sub(text.chars().count()));
        let inner: String = text.chars().take(room).chain(padding).collect();
        self.text(rect.x, middle(rect), &format!("{left}{inner}{right}"));
    }

    fn fill(&mut self, rect: Rect, ch: char) {
        let seen = rect.intersect(self.clip);
        for row in rows_of(seen) {
            columns_of(seen).for_each(|column| self.put(column, row, ch));
        }
    }

    fn sides(&mut self, rect: Rect) {
        for row in rows_of(rect.intersect(self.clip)) {
            self.put(columns_of(rect).start, row, '|');
            self.put(columns_of(rect).end - 1, row, '|');
        }
    }

    fn frame(&mut self, rect: Rect, line: char) {
        self.sides(rect);
        for row in [rows_of(rect).start, rows_of(rect).end - 1] {
            columns_of(rect).for_each(|column| self.put(column, row, line));
            self.put(columns_of(rect).start, row, '+');
            self.put(columns_of(rect).end - 1, row, '+');
        }
    }
}

fn columns_of(rect: Rect) -> std::ops::Range<i32> {
    rect.x.div_euclid(CELL_W)..(rect.right() - 1).div_euclid(CELL_W) + 1
}

fn rows_of(rect: Rect) -> std::ops::Range<i32> {
    rect.y.div_euclid(CELL_H)..(rect.bottom() - 1).div_euclid(CELL_H) + 1
}

fn middle(rect: Rect) -> i32 {
    rect.y + rect.h / 2
}

fn draw_window(grid: &mut Grid, boxes: &[Placed], focused: Option<&str>) {
    let Some((frame, content)) = boxes.split_first() else { return };
    grid.clip = frame.clip;
    if let Parts::Window(part) = &frame.parts {
        draw_frame(grid, frame, part, focused == Some(frame.window));
    }
    content.iter().for_each(|placed| draw_widget(grid, placed));
}

/// The title is part of the top line. The window with the keyboard has a double line.
fn draw_frame(grid: &mut Grid, frame: &Placed, part: &WindowPart, focused: bool) {
    let title_y = middle(part.title_bar);
    let rect = Rect::new(frame.rect.x, title_y, frame.rect.w, frame.rect.bottom() - title_y);
    grid.fill(rect, ' ');
    grid.frame(rect, if focused { '=' } else { '-' });
    if let UiNode::Window { title, .. } = &*frame.node {
        // The buttons are on the left in some themes.
        let is_left = |x: i32| x < rect.x + rect.w / 2;
        let buttons = part.buttons.iter().map(|(_, target)| target.right());
        let left = buttons.filter(|right| is_left(*right)).max().unwrap_or(rect.x + CELL_W);
        grid.text(left, title_y, &format!(" {title} "));
    }
    for (act, target) in &part.buttons {
        let mark = match act {
            Act::Close => "x",
            Act::Minimize => "_",
            Act::Zoom => "^",
        };
        grid.text(target.x + target.w / 2, title_y, mark);
    }
    draw_scroll(grid, part.scroll.as_ref());
}

/// What can't be chosen now is in parentheses.
fn draw_popup(grid: &mut Grid, popup: &Popup) {
    grid.clip = popup.rect;
    grid.fill(popup.rect, ' ');
    for (index, item) in popup.items.iter().enumerate() {
        let mark = if popup.highlighted == Some(index) { '>' } else { ' ' };
        if item.is_divider() {
            grid.field(item.rect, '|', "", '-', '|');
        } else {
            let label = if item.can_choose() { &item.label } else { &format!("({})", item.label) };
            let keys = if item.keys.is_empty() { "" } else { &format!("  {}", item.keys) };
            grid.field(item.rect, '|', &format!("{mark}{label}{keys}"), ' ', '|');
        }
    }
}

/// `:` is the track and `#` the thumb.
fn draw_scroll(grid: &mut Grid, area: Option<&ScrollArea>) {
    let Some(area) = area.filter(|area| area.max > 0) else { return };
    let column = columns_of(area.bar).end - 1;
    rows_of(area.bar).for_each(|row| grid.put(column, row, ':'));
    rows_of(area.thumb).for_each(|row| grid.put(column, row, '#'));
}

fn draw_widget(grid: &mut Grid, placed: &Placed) {
    grid.clip = placed.clip;
    let rect = placed.rect;
    let Rect { x, y, .. } = rect;
    match (&*placed.node, &placed.parts) {
        (UiNode::Column { .. }, Parts::AgentBox(_)) => {
            grid.fill(rect, ' ');
            grid.frame(rect, '*');
        }
        (_, Parts::Notice(part)) => {
            grid.fill(rect, ' ');
            grid.frame(rect, '-');
            for (line, words) in [&part.app, &part.title].into_iter().chain(&part.text) {
                grid.text(line.x, middle(*line), words);
            }
        }
        (UiNode::Window { .. } | UiNode::Column { .. } | UiNode::Permission { .. }, _) => {}
        (UiNode::Row { .. }, Parts::MenuBar | Parts::Dock) => grid.fill(rect, ' '),
        (UiNode::Text { content, .. }, Parts::Strip(_) | Parts::Front) => {
            grid.text(x + CELL_W, middle(rect), content);
        }
        (UiNode::SplitPane { .. }, Parts::Divider(line)) => grid.fill(*line, '|'),
        (UiNode::Group { label, .. }, _) => {
            grid.frame(rect, '-');
            grid.text(x + CELL_W, y, &format!(" {label} "));
        }
        (UiNode::Tabs { labels, selected_index, .. }, Parts::Options(boxes)) => {
            for (index, (tab, label)) in boxes.iter().zip(labels).enumerate() {
                let on = index == *selected_index;
                let label = if on { format!("[{label}]") } else { format!(" {label} ") };
                grid.text(tab.x, middle(*tab), &label);
            }
        }
        (UiNode::Text { content, .. }, Parts::Clock) => grid.text(x, middle(rect), content),
        (UiNode::Text { content, .. }, Parts::Lines(lines)) => {
            let step = rect.h / (lines.len() as i32).max(1);
            for (line, row) in lines.iter().zip(0..) {
                grid.text(x, y + row * step + step / 2, &content[line.clone()]);
            }
        }
        (
            UiNode::Text { content: text, .. } | UiNode::Link { label: text, .. },
            Parts::Fragments(pieces),
        ) => {
            for piece in pieces {
                grid.text(piece.rect.x, middle(piece.rect), &text[piece.range.clone()]);
            }
        }
        (UiNode::Icon { label, .. }, _) => {
            grid.text(x + rect.w / 2 - CELL_W, y + CELL_H, "{#}");
            grid.text(x + 3, rect.bottom() - CELL_H / 2, label);
        }
        (UiNode::Progress { value, max }, _) => {
            let cells = (columns_of(rect).count() as i32 - 2).max(0) as f32;
            let done = (cells * progress_share(*value, *max)).round() as usize;
            grid.field(rect, '[', &"#".repeat(done), '.', ']');
        }
        (UiNode::Chart { .. }, _) => {
            let columns = columns_of(rect).count();
            let shares =
                chart_of(&placed.node).map(|chart| chart.shares(columns)).unwrap_or_default();
            let heights = "▁▂▃▄▅▆▇█".chars().collect::<Vec<_>>();
            let bar = |share: &f32| heights[(share * 7.0).round() as usize];
            grid.text(x, middle(rect), &shares.iter().map(bar).collect::<String>());
        }
        (UiNode::Diff { .. }, Parts::Diff(part)) => {
            for row in &part.rows {
                let left = match &row.content {
                    RowContent::File(text) => format!("= {text}"),
                    RowContent::Skipped(text) => format!("  … {text}"),
                    RowContent::Lines([left, right]) => {
                        let right_x = x + part.columns[0];
                        grid.text(right_x, y + row.y + part.line_h / 2, &diff_line(right.as_ref()));
                        diff_line(left.as_ref())
                    }
                };
                grid.text(x, y + row.y + part.line_h / 2, &left);
            }
        }
        (UiNode::Slider { .. }, Parts::Slider(slider)) => {
            let cells = (columns_of(rect).count() as i32 - 3).max(0) as f32;
            let before = "=".repeat((cells * slider.share).round() as usize);
            grid.field(rect, '|', &format!("{before}O"), '-', '|');
        }
        (UiNode::Separator, _) => {
            let line = "-".repeat(columns_of(rect).count());
            grid.text(x, middle(rect), &line);
        }
        (UiNode::BitmapBox { .. }, _) => grid.fill(rect, '%'),
        (UiNode::Button { label, icon: Some(icon), disabled, .. }, _) if label.is_empty() => {
            let name: String = icon_name(*icon).chars().take(2).collect();
            let name = if *disabled { format!("({name})") } else { format!("[{name}]") };
            grid.text(x, middle(rect), &name);
        }
        (UiNode::Button { label, kind, disabled, .. }, _) => {
            let label = match (kind, disabled) {
                (ButtonKind::Fix, _) => label.clone(),
                (ButtonKind::Ghost, _) => format!("<{label} Tab>"),
                (_, true) => format!("({label})"),
                (_, false) => format!("[{label}]"),
            };
            grid.text(x, middle(rect), &label);
        }
        (UiNode::Checkbox { label, checked, .. }, _) => {
            let mark = if *checked { 'x' } else { ' ' };
            grid.text(x, middle(rect), &format!("[{mark}] {label}"));
        }
        (UiNode::Radio { options, selected_index, .. }, Parts::Options(boxes)) => {
            for (index, (option, label)) in boxes.iter().zip(options).enumerate() {
                let mark = if index == *selected_index { 'o' } else { ' ' };
                grid.text(x, middle(*option), &format!("({mark}) {label}"));
            }
        }
        (UiNode::Select { options, selected_index, .. }, _) => {
            let chosen = options.get(*selected_index).map_or("", String::as_str);
            grid.field(rect, '[', chosen, ' ', 'v');
        }
        (UiNode::Menu { label, .. }, _) => grid.text(x + 6, middle(rect), label),
        (UiNode::Input { rows: 0..=1, placeholder, .. }, Parts::TextArea(area)) => {
            let text = if area.text.is_empty() { placeholder } else { &area.text };
            grid.field(rect, '|', text, '_', '|');
        }
        (UiNode::Input { .. }, Parts::TextArea(area)) => {
            grid.sides(rect);
            grid.clip = area.view.intersect(placed.clip);
            for (line, row) in area.lines.iter().zip(0..) {
                grid.text(
                    area.x + 1,
                    area.y + row * area.line_h + area.line_h / 2,
                    &area.text[line.clone()],
                );
            }
            grid.clip = placed.clip;
            draw_scroll(grid, area.scroll.as_ref());
        }
        (UiNode::List { items, notes, depths, selected_index, .. }, Parts::Rows(part)) => {
            grid.sides(rect);
            let indent = |(row, item): (usize, &String)| {
                "  ".repeat(depths.get(row).copied().unwrap_or(0).into()) + item
            };
            let items: Vec<String> = items.iter().enumerate().map(indent).collect();
            draw_rows(grid, placed, part, *selected_index, |row, column| {
                if column == 0 { items.get(row) } else { notes.get(row) }
            });
        }
        (UiNode::Steps { items, selected_index, .. }, Parts::Rows(part)) => {
            grid.sides(rect);
            let line = |item: &StepItem| {
                let indent = "  ".repeat(usize::from(item.depth));
                format!("{indent}{} {} {}", item.stage.word(), item.label, item.detail)
            };
            let lines: Vec<String> = items.iter().map(line).collect();
            draw_rows(grid, placed, part, *selected_index, |row, _| lines.get(row));
        }
        (UiNode::Table { headers, rows, selected_index, .. }, Parts::Rows(part)) => {
            grid.sides(rect);
            for ((column, _), title) in part.columns.iter().zip(headers) {
                grid.text(column + 5, middle(part.header), title);
            }
            draw_rows(grid, placed, part, *selected_index, |row, column| {
                rows.get(row).and_then(|row| row.get(column))
            });
        }
        (UiNode::Feed { .. }, Parts::Feed(part)) => draw_feed(grid, placed, part),
        (UiNode::Document { .. }, Parts::Document(part)) => draw_document(grid, placed, part),
        (UiNode::Terminal { .. }, Parts::Terminal(part)) => {
            for (row, row_y) in part.shown_rows() {
                grid.text(part.x, row_y + part.line_h / 2, &part.text[row.range.clone()]);
            }
            draw_scroll(grid, part.scroll.as_ref());
        }
        (UiNode::ChatLog { lines, .. }, Parts::ChatLog(part)) => {
            for row in part.shown_rows() {
                let row_y = row.y + part.line_h / 2;
                if let Some(line) = lines.get(row.line).filter(|_| !row.head.is_empty()) {
                    grid.text(part.time_x, row_y, &line.time);
                    grid.text(part.names_x, row_y, &line.who);
                }
                grid.text(part.words_x, row_y, &part.text[row.words.clone()]);
            }
            draw_scroll(grid, part.scroll.as_ref());
        }
        (UiNode::Scroll { .. }, Parts::Scroll(area)) => {
            grid.sides(rect);
            draw_scroll(grid, Some(area));
        }
        _ => {}
    }
}

/// `>` marks the selected row.
fn diff_line(cell: Option<&DiffCell>) -> String {
    let Some(cell) = cell else { return String::new() };
    let sign = match cell.kind {
        DiffKind::Added => '+',
        DiffKind::Removed => '-',
        _ => ' ',
    };
    format!("{sign} {}", cell.pieces.first().map_or("", String::as_str))
}

fn draw_rows<'t>(
    grid: &mut Grid,
    placed: &Placed,
    part: &RowsPart,
    selected: Option<usize>,
    text_of: impl Fn(usize, usize) -> Option<&'t String>,
) {
    grid.clip = part.view.intersect(placed.clip);
    for (index, row) in &part.rows {
        for (column, (x, _)) in part.columns.iter().enumerate() {
            grid.text(x + 5, middle(*row), text_of(*index, column).map_or("", String::as_str));
        }
        if selected == Some(*index) {
            grid.text(row.x, middle(*row), ">");
        }
    }
    grid.clip = placed.clip;
    draw_scroll(grid, part.scroll.as_ref());
}
