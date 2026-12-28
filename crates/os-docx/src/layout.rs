//! Puts the blocks of a text in the order of its new lines. Lines that are still there keep their place among
//! everything that doesn't show, and new ones look like those around them. [`keeping`] has what belongs to no line.

mod keeping;

use std::collections::HashMap;

use os_core::{Line, LineKind};

use crate::Refused;
use crate::columns::{Changed, change_table, table_of};
use crate::comparing::is_same;
use crate::flow::{Block, BlockKind, Container, Flow, outside_of_tables};
use crate::maker::{Maker, Sample};
use crate::paragraph::{Item, Paragraph, Run};
use crate::rows;

use self::keeping::attach;

/// So many lines around a new one are looked at for one like it.
const MOST_AROUND: usize = 40;

/// Something in the new text.
struct Placed {
    kind: BlockKind,
    inside: Option<usize>,
    body: Body,
}

enum Body {
    /// As the file has it. For a paragraph with the number of its line.
    Raw(String, usize),
    Made(Box<Paragraph>),
}

struct Layout<'m, 'f, 'x> {
    maker: &'m mut Maker,
    flow: &'f Flow<'x>,
    old: &'f [Line],
    /// The blocks that are lines.
    leaves: Vec<usize>,
    containers: Vec<Container>,
    placed: Vec<Placed>,
    /// Half of a field, which waits for the next paragraph.
    waiting: Vec<(Item, Option<Run>)>,
    /// The tables that have other columns now, by their container.
    columns: HashMap<usize, Changed>,
    /// Sections that are gone, and how much of the text is before them.
    sections: Vec<(usize, String)>,
}

/// The XML of a text, or of a cell. `old` are the lines of `flow`, and an origin in `new` is one of them.
pub fn put_together(
    maker: &mut Maker,
    flow: &Flow,
    old: &[Line],
    new: &[Line],
) -> Result<String, Refused> {
    let shows = |at: &usize| flow.blocks[*at].kind != BlockKind::Hidden;
    let leaves: Vec<usize> = (0..flow.blocks.len()).filter(shows).collect();
    let containers = flow.containers.clone();
    let mut layout = Layout {
        maker,
        flow,
        old,
        leaves,
        containers,
        placed: Vec::new(),
        waiting: Vec::new(),
        columns: HashMap::new(),
        sections: Vec::new(),
    };
    let origins: Vec<Option<usize>> = new.iter().map(|line| layout.origin_of(line)).collect();
    layout.find_columns(new, &origins)?;
    let stays = in_order(&origins);
    let mut used = vec![false; layout.leaves.len()];
    origins.iter().flatten().for_each(|leaf| used[*leaf] = true);
    // Those that keep their place are the real ones, and all others are copies.
    let mut is_taken = vec![false; layout.leaves.len()];
    origins.iter().zip(&stays).filter(|(_, stays)| **stays).for_each(|(leaf, _)| {
        leaf.iter().for_each(|leaf| is_taken[*leaf] = true);
    });
    let mut next = 0;
    for (index, line) in new.iter().enumerate() {
        if let (Some(leaf), true) = (origins[index], stays[index]) {
            let block = layout.leaves[leaf];
            layout.keep_hidden(next..block, &used)?;
            layout.place(leaf, line, flow.blocks[block].inside, true)?;
            next = block + 1;
            continue;
        }
        let after = (index + 1..new.len()).find(|at| stays[*at]).and_then(|at| origins[at]);
        let after = after.map(|leaf| &flow.blocks[layout.leaves[leaf]]);
        let inside = layout.place_for(line, after);
        match origins[index] {
            Some(leaf) => {
                let is_first = !std::mem::replace(&mut is_taken[leaf], true);
                layout.place(leaf, line, inside, is_first)?;
            }
            None => layout.place_new(line, inside, next)?,
        }
    }
    layout.keep_hidden(next..flow.blocks.len(), &used)?;
    layout.finish()
}

impl Layout<'_, '_, '_> {
    /// The line that a new one was, if it is still of the same kind of block.
    fn origin_of(&self, line: &Line) -> Option<usize> {
        let leaf = usize::try_from(line.origin?).ok()?;
        let block = &self.flow.blocks[*self.leaves.get(leaf)?];
        let is_row = block.kind == BlockKind::Row;
        let is_table = block.kind == BlockKind::Table && line.text != self.old[leaf].text;
        (is_row == (line.kind == LineKind::Row) && !is_table).then_some(leaf)
    }

    /// Finds the tables with other columns than in the file, and gives them their widths.
    fn find_columns(&mut self, new: &[Line], origins: &[Option<usize>]) -> Result<(), Refused> {
        let mut tables: HashMap<usize, Vec<(&Line, &Line)>> = HashMap::new();
        for (line, leaf) in new.iter().zip(origins) {
            let Some(leaf) = leaf.filter(|_| line.kind == LineKind::Row) else { continue };
            let inside = self.flow.blocks[self.leaves[leaf]].inside;
            if let Some(table) = table_of(&self.containers, inside) {
                tables.entry(table).or_default().push((&self.old[leaf], line));
            }
        }
        for (table, rows) in tables {
            if let Some((changed, open)) = change_table(&self.containers[table].open, &rows)? {
                self.containers[table].open = open;
                self.columns.insert(table, changed);
            }
        }
        Ok(())
    }

    /// Puts a line of the file into the text. `is_first` when it is there for the first time, and not a copy.
    fn place(
        &mut self,
        leaf: usize,
        line: &Line,
        inside: Option<usize>,
        is_first: bool,
    ) -> Result<(), Refused> {
        let block: &Block = &self.flow.blocks[self.leaves[leaf]];
        let old = &self.old[leaf];
        let kind = block.kind;
        let table = table_of(&self.containers, block.inside);
        let columns = table.and_then(|table| self.columns.get(&table));
        let body = match kind {
            BlockKind::Paragraph if !is_first => {
                let mut paragraph = self.maker.read(block.raw, &old.text)?;
                // A bookmark or a comment can't be in two places.
                paragraph.items.retain(|item| !matches!(item, Item::Hidden { .. }));
                paragraph.props.remove(&["sectPr"]);
                paragraph.open = Paragraph::empty(&self.maker.prefix).open;
                Body::Made(Box::new(self.maker.change(paragraph, line, None)?))
            }
            BlockKind::Row if columns.is_some() => {
                Body::Raw(rows::change(self.maker, block.raw, old, line, columns)?, leaf)
            }
            _ if is_same(old, line) => Body::Raw(block.raw.into(), leaf),
            BlockKind::Paragraph => {
                let paragraph = self.maker.read(block.raw, &old.text)?;
                let run = self.sample(line, leaf, leaf + 1)?.run;
                Body::Made(Box::new(self.maker.change(paragraph, line, run)?))
            }
            BlockKind::Row => {
                Body::Raw(rows::change(self.maker, block.raw, old, line, None)?, leaf)
            }
            _ => Body::Raw(block.raw.into(), leaf),
        };
        self.add(Placed { kind, inside, body })
    }

    /// `next` is the first block that isn't in the text yet.
    fn place_new(
        &mut self,
        line: &Line,
        inside: Option<usize>,
        next: usize,
    ) -> Result<(), Refused> {
        let near = self.leaves.partition_point(|leaf| *leaf < next);
        if line.kind == LineKind::Row {
            let cells = rows::cells_in(line);
            let around = (0..near)
                .rev()
                .take(MOST_AROUND)
                .chain(near..self.leaves.len().min(near + MOST_AROUND));
            let table = table_of(&self.containers, inside);
            let columns = table.and_then(|table| self.columns.get(&table));
            if columns.is_some_and(|columns| columns.like.len() != cells) {
                return Err(Refused::Cells);
            }
            let is_like = |leaf: &usize| {
                let (old, block) = (&self.old[*leaf], &self.flow.blocks[self.leaves[*leaf]]);
                old.kind == LineKind::Row
                    && match columns {
                        Some(_) => table_of(&self.containers, block.inside) == table,
                        None => rows::cells_in(old) == cells,
                    }
            };
            let like = around
                .into_iter()
                .find(is_like)
                .map(|leaf| self.flow.blocks[self.leaves[leaf]].raw);
            let row = rows::new(self.maker, like, line, columns)?;
            // It has no line in the file, but nothing ever asks for that of a row.
            return self.add(Placed {
                kind: BlockKind::Row,
                inside,
                body: Body::Raw(row, usize::MAX),
            });
        }
        let sample = self.sample(line, near, near)?;
        let paragraph = self.maker.new_paragraph(line, sample)?;
        self.add(Placed {
            kind: BlockKind::Paragraph,
            inside,
            body: Body::Made(Box::new(paragraph)),
        })
    }

    /// The closest paragraph of the same kind, before `before` or from `after` on.
    fn sample(&self, line: &Line, before: usize, after: usize) -> Result<Sample, Refused> {
        let is_like = |leaf: &usize| {
            let is_paragraph = self.flow.blocks[self.leaves[*leaf]].kind == BlockKind::Paragraph;
            is_paragraph && self.old[*leaf].kind == line.kind
        };
        let most = self.leaves.len();
        let above = || (0..before.min(most)).rev().take(MOST_AROUND).filter(is_like);
        let below = || (after.min(most)..most).take(MOST_AROUND).filter(is_like);
        let has_text = |leaf: &usize| !self.old[*leaf].text.is_empty();
        let found =
            above().find(has_text).or_else(|| below().find(has_text)).or_else(|| above().next());
        let Some(leaf) = found else { return Ok(Sample::default()) };
        let paragraph =
            self.maker.read(self.flow.blocks[self.leaves[leaf]].raw, &self.old[leaf].text)?;
        self.maker.sample_of(&paragraph)
    }

    /// The container for a new line. `after` is the next block that stays.
    fn place_for(&mut self, line: &Line, after: Option<&Block>) -> Option<usize> {
        let before = self.placed.iter().rfind(|it| it.kind != BlockKind::Hidden);
        let before = before.map(|it| (it.kind, it.inside));
        if line.kind != LineKind::Row {
            let inside = before.map_or(after.and_then(|it| it.inside), |(_, inside)| inside);
            return outside_of_tables(&self.containers, inside);
        }
        match (before, after) {
            (Some((BlockKind::Row, inside)), _) => inside,
            (_, Some(block)) if block.kind == BlockKind::Row => block.inside,
            _ => {
                let inside =
                    outside_of_tables(&self.containers, before.and_then(|(_, inside)| inside));
                let (open, close) = rows::table(rows::cells_in(line), &self.maker.prefix);
                self.containers.push(Container { open, close, inside, is_table: true });
                Some(self.containers.len() - 1)
            }
        }
    }

    fn add(&mut self, mut placed: Placed) -> Result<(), Refused> {
        if placed.kind == BlockKind::Paragraph && !self.waiting.is_empty() {
            let waiting = std::mem::take(&mut self.waiting);
            attach(self.made(&mut placed)?, waiting, true);
        }
        self.placed.push(placed);
        Ok(())
    }

    /// A paragraph that can be changed.
    fn made<'p>(&self, placed: &'p mut Placed) -> Result<&'p mut Paragraph, Refused> {
        if let Body::Raw(raw, leaf) = &placed.body {
            placed.body = Body::Made(Box::new(self.maker.read(raw, &self.old[*leaf].text)?));
        }
        match &mut placed.body {
            Body::Made(paragraph) => Ok(paragraph),
            Body::Raw(..) => Err(Refused::Lost("a paragraph".into())),
        }
    }
}

/// Which lines keep their place: as many as possible that are still in their order. The others have moved.
fn in_order(origins: &[Option<usize>]) -> Vec<bool> {
    // The usual way: for each length, the line that ends such a row with the smallest origin.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: HashMap<usize, usize> = HashMap::new();
    for (index, origin) in origins.iter().enumerate() {
        let Some(origin) = origin else { continue };
        let length = ends.partition_point(|end| origins[*end] < Some(*origin));
        if let Some(last) = length.checked_sub(1) {
            before.insert(index, ends[last]);
        }
        match ends.get_mut(length) {
            Some(end) => *end = index,
            None => ends.push(index),
        }
    }
    let mut stays = vec![false; origins.len()];
    let mut next = ends.last().copied();
    while let Some(index) = next {
        stays[index] = true;
        next = before.get(&index).copied();
    }
    stays
}
