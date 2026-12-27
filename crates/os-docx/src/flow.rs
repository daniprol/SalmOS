//! Splits the text of a document, or of a cell, into the pieces that become lines and everything between them. Put
//! together again, they are what was there, byte by byte.

use os_office::xml::{Element, Kind, Pieces};
use os_office::{Unreadable, broken};

use crate::props::child;

/// Things are not deeper in one another in a real document.
const MOST_DEEP: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BlockKind {
    Paragraph,
    /// A row of a table.
    Row,
    /// A cell of a row.
    Cell,
    /// A whole table in a cell.
    Table,
    /// Something that doesn't show, such as the start of a bookmark.
    Hidden,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block<'a> {
    pub raw: &'a str,
    pub kind: BlockKind,
    /// The container that it is in.
    pub inside: Option<usize>,
}

/// Something around blocks, such as a table.
#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    /// Everything up to the first block, with the properties.
    pub open: String,
    pub close: String,
    pub inside: Option<usize>,
    pub is_table: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flow<'a> {
    pub blocks: Vec<Block<'a>>,
    pub containers: Vec<Container>,
}

/// What is looked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Of {
    /// The text of a document: paragraphs and the rows of tables.
    Document,
    /// Its cells.
    Row,
    /// Its paragraphs. A table in it is one block.
    Cell,
}

impl<'a> Flow<'a> {
    pub fn read(inner: &'a str, of: Of) -> Result<Self, Unreadable> {
        let mut flow = Flow::default();
        flow.add(inner, of, None, 0)?;
        Ok(flow)
    }

    fn add(
        &mut self,
        inner: &'a str,
        of: Of,
        inside: Option<usize>,
        deep: usize,
    ) -> Result<(), Unreadable> {
        if deep > MOST_DEEP {
            return Err(broken("too much is in one another"));
        }
        let mut pieces = Pieces::new(inner);
        while let Some(piece) = pieces.read()? {
            if !matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
                self.blocks.push(Block { raw: piece.raw, kind: BlockKind::Hidden, inside });
                continue;
            }
            let name = piece.name().to_string();
            let element = pieces.element(&piece)?;
            let kind = match (name.as_str(), of) {
                ("p", Of::Document | Of::Cell) => BlockKind::Paragraph,
                ("tr", Of::Document) => BlockKind::Row,
                ("tc", Of::Row) => BlockKind::Cell,
                ("tbl", Of::Cell) => BlockKind::Table,
                ("tbl", Of::Document) | ("sdt" | "customXml", _) => {
                    self.add_container(&element, of, inside, deep)?;
                    continue;
                }
                _ => BlockKind::Hidden,
            };
            self.blocks.push(Block { raw: element.raw, kind, inside });
        }
        Ok(())
    }

    /// A container without a block that shows is only something hidden.
    fn add_container(
        &mut self,
        element: &Element<'a>,
        of: Of,
        inside: Option<usize>,
        deep: usize,
    ) -> Result<(), Unreadable> {
        let is_table = element.tag.name.ends_with("tbl");
        let content = match element.tag.name.ends_with("sdt") {
            true => child(element.inner, "sdtContent")?.map_or("", |content| content.inner),
            false => behind_properties(element.inner)?,
        };
        let (blocks, containers) = (self.blocks.len(), self.containers.len());
        if !content.is_empty() {
            let start = offset(element.raw, content);
            self.containers.push(Container {
                open: element.raw[..start].into(),
                close: element.raw[start + content.len()..].into(),
                inside,
                is_table,
            });
            self.add(content, of, Some(containers), deep + 1)?;
        }
        if self.blocks[blocks..].iter().all(|block| block.kind == BlockKind::Hidden) {
            self.blocks.truncate(blocks);
            self.containers.truncate(containers);
            self.blocks.push(Block { raw: element.raw, kind: BlockKind::Hidden, inside });
        }
        Ok(())
    }
}

/// The containers around a place, from the outside.
pub fn path(containers: &[Container], inside: Option<usize>) -> Vec<usize> {
    let mut path: Vec<usize> =
        std::iter::successors(inside, |container| containers[*container].inside).collect();
    path.reverse();
    path
}

/// The closest container around a place that is in no table.
pub fn outside_of_tables(containers: &[Container], inside: Option<usize>) -> Option<usize> {
    let path = path(containers, inside);
    match path.iter().position(|it| containers[*it].is_table) {
        Some(at) => at.checked_sub(1).map(|at| path[at]),
        None => inside,
    }
}

/// Where a part of a text begins in it.
pub fn offset(all: &str, part: &str) -> usize {
    part.as_ptr() as usize - all.as_ptr() as usize
}

/// What comes after the properties at the start of a table.
fn behind_properties(inner: &str) -> Result<&str, Unreadable> {
    let mut pieces = Pieces::new(inner);
    let mut at = 0;
    while let Some(piece) = pieces.read()? {
        let is_element = matches!(piece.kind, Kind::Open(_) | Kind::Empty(_));
        if is_element && !matches!(piece.name(), "tblPr" | "tblGrid" | "customXmlPr") {
            break;
        }
        at += if is_element { pieces.element(&piece)?.raw.len() } else { piece.raw.len() };
    }
    Ok(&inner[at..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = concat!(
        "\n<w:p>1</w:p><w:bookmarkStart/><w:tbl><w:tblPr/><w:tblGrid/> <w:tr>2</w:tr><w:sdt><w:sdtPr/>",
        "<w:sdtContent><w:tr>3</w:tr></w:sdtContent></w:sdt></w:tbl><w:sdt><w:sdtContent/></w:sdt><w:p/><w:sectPr/>",
    );

    #[test]
    fn a_text_is_split_and_whole_again() {
        let flow = Flow::read(TEXT, Of::Document).unwrap();
        let shown = flow.blocks.iter().filter(|block| block.kind != BlockKind::Hidden);
        let shown: Vec<_> = shown
            .map(|block| (block.raw, block.kind, path(&flow.containers, block.inside)))
            .collect();
        let expected = [
            ("<w:p>1</w:p>", BlockKind::Paragraph, vec![]),
            ("<w:tr>2</w:tr>", BlockKind::Row, vec![0]),
            ("<w:tr>3</w:tr>", BlockKind::Row, vec![0, 1]),
            ("<w:p/>", BlockKind::Paragraph, vec![]),
        ];
        assert_eq!(shown, expected);
        assert_eq!(flow.containers[0].open, "<w:tbl><w:tblPr/><w:tblGrid/> ");
        assert_eq!(outside_of_tables(&flow.containers, Some(1)), None);
    }

    #[test]
    fn a_table_in_a_cell_is_one_block() {
        let flow = Flow::read("<w:tcPr/><w:tbl><w:tr/></w:tbl><w:p/>", Of::Cell).unwrap();
        let kinds: Vec<_> = flow.blocks.iter().map(|block| block.kind).collect();
        assert_eq!(kinds, [BlockKind::Hidden, BlockKind::Table, BlockKind::Paragraph]);
    }

    #[test]
    fn no_file_goes_too_deep() {
        let deep =
            "<w:sdt><w:sdtContent>".repeat(500) + "<w:p/>" + &"</w:sdtContent></w:sdt>".repeat(500);
        assert!(Flow::read(&deep, Of::Document).is_err());
    }
}
