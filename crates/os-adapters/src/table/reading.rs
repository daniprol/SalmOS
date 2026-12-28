//! An Excel file as the lines of a document: the names, and then each sheet with its rows. A line knows which row it
//! was, and the title of a sheet knows the same about its columns. So [`writing`](super::writing) finds out later
//! what came and what went.

use os_core::document::cells::{CELL, with_cell};
use os_core::document::charts::{self, Chart, Series};
use os_core::document::content::{self, words_for};
use os_core::document::looks::{self, CellLook, CellMark, CellStyle, MOST_COLUMNS};
use os_core::{FileLines, Line, LineKind, OsError, tr, tr_with};
use os_xlsx::{Area, Content, Look, OpenSheet, Opened, Place, Refused, Side, Whole, open};

/// A file with more rows can't be shown. Every row up to the last one is a line, also an empty one.
const MOST_ROWS: usize = 200_000;
/// So many rows after the last one with words still show their colors.
const ROWS_WITH_LOOKS: u32 = 200;

/// Also what somebody else may have made to do harm, so only the program for that calls it.
pub fn read(bytes: &[u8]) -> Result<FileLines, OsError> {
    let opened = open(bytes).map_err(in_words)?;
    let read_only = opened
        .is_from_1904
        .then(|| tr("its days count from 1904, as in old files of a Mac").to_string());
    Ok(FileLines { lines: lines_of(&opened)?, read_only })
}

pub(super) fn lines_of(opened: &Opened) -> Result<Vec<Line>, OsError> {
    if opened.sheets.is_empty() {
        return Err(OsError::File(tr("it has no sheet with cells").into()));
    }
    let mut lines = Vec::new();
    for (index, name) in (0..).zip(&opened.names) {
        let sheet = name.sheet.and_then(|sheet| opened.sheets.get(sheet));
        let sheet = sheet.map_or("", |sheet| &sheet.name);
        let text = format!("{}{CELL}={}{CELL}{sheet}", name.name, name.formula);
        lines.push(Line {
            kind: LineKind::Name,
            origin: Some(index),
            ..Line::from(&*text.replace('\n', " "))
        });
    }
    for sheet in &opened.sheets {
        for chart in &sheet.charts {
            let series = chart.series.iter().map(|series| Series {
                has_bars: series.has_bars,
                name: series.name.clone(),
                labels: series.labels.clone(),
                values: series.values.clone(),
            });
            let series = series.collect();
            let chart = Chart { name: chart.name.clone(), series };
            lines.extend(charts::lines_for(&chart, &sheet.name));
        }
    }
    for (index, sheet) in (0..).zip(&opened.sheets) {
        lines.push(Line {
            kind: LineKind::Sheet,
            origin: Some(index),
            cells: columns_of(sheet),
            ..Line::from(&*sheet.name)
        });
        lines.extend(rows_of(sheet, &opened.looks)?);
    }
    Ok(lines)
}

/// Why a file can't be opened or changed, for people.
pub(super) fn in_words(refused: Refused) -> OsError {
    let words = match refused {
        Refused::Broken(reason) => {
            tr_with("this is not an Excel file, or it is broken: {reason}", &[("reason", &reason)])
        }
        Refused::Password => tr("the file has a password, and can't be opened here").into(),
        Refused::Old => {
            tr("the file has the format of an older Office. Save it there in the new one").into()
        }
        Refused::TooLarge => tr("the file is too large").into(),
        Refused::Signed => tr("the file has a signature, which every change would break").into(),
        Refused::NoSheet(name) => tr_with("there is no sheet called “{name}”", &[("name", &name)]),
        Refused::SheetName(name) => tr_with("a sheet can't be called “{name}”", &[("name", &name)]),
        Refused::LastSheet => tr("a file needs a sheet that isn't hidden").into(),
        Refused::Cuts(whole) => tr(match whole {
            Whole::Table => "this change would cut through a table",
            Whole::Filter => "this change would cut through a filter",
            Whole::Pivot => "this change would cut through a pivot table",
            Whole::Array => "this change would cut through a formula that fills several cells",
            Whole::Merged => "this change would cut through merged cells",
            Whole::Drawing => "this change would cut through a picture or a chart",
            Whole::ManySheets => "this change would cut through a formula about several sheets",
        })
        .into(),
        Refused::NoRoom => tr("something would be pushed off the end of the sheet").into(),
        Refused::Content(what) => tr_with("this can't be in a cell: {what}", &[("what", &what)]),
        Refused::Unknown(what) => {
            tr_with("SalmOS doesn't know how to move this: {what}", &[("what", &what)])
        }
    };
    OsError::File(words)
}

/// What is special about the columns.
fn columns_of(sheet: &OpenSheet) -> Vec<CellMark> {
    let mut marks = vec![CellMark { from: 0, to: MOST_COLUMNS, look: CellLook::Origin(0) }];
    let mut mark = |from: u32, to: u32, look| {
        marks.push(CellMark { from: from as usize, to: to as usize, look });
    };
    for columns in &sheet.columns {
        if let Some(width) = columns.width {
            mark(columns.first, columns.last + 1, CellLook::Width(width.round() as u32));
        }
        if columns.is_hidden {
            mark(columns.first, columns.last + 1, CellLook::Hidden);
        }
    }
    if sheet.is_hidden {
        mark(0, MOST_COLUMNS as u32, CellLook::Hidden);
    }
    if sheet.frozen != Place::new(0, 0) {
        mark(0, sheet.frozen.column, CellLook::Frozen(sheet.frozen.row as usize));
    }
    looks::tidy(&mut marks);
    marks
}

fn rows_of(sheet: &OpenSheet, styles: &[Look]) -> Result<Vec<Line>, OsError> {
    let with_words = sheet.cells.iter().filter(|cell| cell.content != Content::Empty);
    let ends = with_words.map(|cell| cell.at.row).chain(sheet.comments.keys().map(|at| at.row));
    let end = ends.chain(sheet.merged.iter().map(|area| area.last.row)).max().unwrap_or(0);
    let last = sheet.cells.last().map_or(0, |cell| cell.at.row);
    let end = end.max(last.min(end + ROWS_WITH_LOOKS)) as usize;
    if end >= MOST_ROWS {
        return Err(OsError::File(tr("it has too many rows").into()));
    }
    let empty = Line { kind: LineKind::Row, ..Line::default() };
    let mut lines = vec![empty; end + 1];
    for (origin, line) in (0..).zip(&mut lines) {
        line.origin = Some(origin);
    }
    for cell in &sheet.cells {
        let Some(line) = lines.get_mut(cell.at.row as usize) else { continue };
        let column = cell.at.column as usize;
        let style = styles.get(cell.look).map(style_of).unwrap_or_default();
        let words = words_for(&content_of(&cell.content), style.format.as_deref());
        if !words.is_empty() {
            line.text = with_cell(&line.text, CELL, column, &words);
        }
        for look in style.looks() {
            match line.cells.iter_mut().find(|mark| mark.to == column && mark.look == look) {
                Some(mark) => mark.to += 1,
                None => line.cells.push(CellMark { from: column, to: column + 1, look }),
            }
        }
    }
    for area in &sheet.merged {
        if let Some(line) = lines.get_mut(area.first.row as usize) {
            line.cells.push(merged(area));
        }
    }
    for (at, text) in &sheet.comments {
        if let Some(line) = lines.get_mut(at.row as usize) {
            let (from, look) = (at.column as usize, CellLook::Comment(text.clone()));
            line.cells.push(CellMark { from, to: from + 1, look });
        }
    }
    lines.iter_mut().for_each(|line| looks::tidy(&mut line.cells));
    Ok(lines)
}

fn merged(area: &Area) -> CellMark {
    let rows = (area.last.row - area.first.row + 1) as usize;
    let (from, to) = (area.first.column as usize, area.last.column as usize + 1);
    CellMark { from, to, look: CellLook::Merged(rows) }
}

fn style_of(look: &Look) -> CellStyle {
    CellStyle {
        format: look.format.clone(),
        bold: look.bold,
        italic: look.italic,
        underlined: look.underlined,
        struck: look.struck,
        ink: look.ink,
        ground: look.ground,
        side: look.side.map(|side| match side {
            Side::Left => looks::Side::Left,
            Side::Center => looks::Side::Center,
            Side::Right => looks::Side::Right,
        }),
    }
}

pub(super) fn look_of(style: &CellStyle) -> Look {
    Look {
        format: style.format.clone(),
        bold: style.bold,
        italic: style.italic,
        underlined: style.underlined,
        struck: style.struck,
        ink: style.ink,
        ground: style.ground,
        side: style.side.map(|side| match side {
            looks::Side::Left => Side::Left,
            looks::Side::Center => Side::Center,
            looks::Side::Right => Side::Right,
        }),
    }
}

fn content_of(content: &Content) -> content::Content {
    match content {
        Content::Empty => content::Content::Empty,
        Content::Number(number) => content::Content::Number(*number),
        Content::Text(text) => content::Content::Text(text.clone()),
        Content::Bool(is_true) => content::Content::Bool(*is_true),
        Content::Error(error) => content::Content::Error(error.clone()),
        Content::Formula(formula) => content::Content::Formula(formula.clone()),
    }
}
