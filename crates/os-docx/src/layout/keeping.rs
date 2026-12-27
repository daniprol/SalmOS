//! What is between the lines of a text and belongs to none of them: bookmarks, half of a field, the end of a section.
//! When a line goes away, they go on to its neighbor.

use os_office::Unreadable;
use os_office::xml::{find_all, replace};

use super::{Body, Layout, Placed};
use crate::Refused;
use crate::flow::{BlockKind, path};
use crate::paragraph::{Item, Paragraph, Role, Run};
use crate::props::attribute_of;
use crate::rows;
use crate::tidying::tidy;

impl Layout<'_, '_, '_> {
    /// Goes over blocks that are no line any more. What doesn't show stays. `used` are the lines that are somewhere.
    pub(super) fn keep_hidden(
        &mut self,
        blocks: std::ops::Range<usize>,
        used: &[bool],
    ) -> Result<(), Refused> {
        let mut items: Vec<(Item, Option<Run>)> = Vec::new();
        // Where the first line was that is gone, and what it was in.
        let mut place = None;
        for at in blocks {
            let block = &self.flow.blocks[at];
            if block.kind == BlockKind::Hidden {
                self.placed.push(Placed {
                    kind: block.kind,
                    inside: block.inside,
                    body: Body::Raw(block.raw.into(), 0),
                });
                continue;
            }
            let leaf = self.leaves.partition_point(|leaf| *leaf < at);
            if used[leaf] {
                continue;
            }
            place.get_or_insert((self.placed.len(), block.inside));
            let mut section = None;
            for paragraph in rows::paragraphs(self.maker, block, &self.old[leaf])? {
                section = section.or(paragraph.props.raw("sectPr").map(String::from));
                for item in paragraph.items.iter().filter(|item| item.letter().is_none()) {
                    let mut run = match item {
                        Item::Hidden { run: Some(run), .. } => Some(paragraph.runs[*run].clone()),
                        _ => None,
                    };
                    // It can be the style of its paragraph that hides it.
                    if let (Item::Hidden { role: Role::Text, .. }, Some(run)) = (item, &mut run) {
                        run.props.set("vanish", Some(format!("<{}vanish/>", self.maker.prefix)));
                    }
                    items.push((item.clone(), run));
                }
            }
            if let Some(section) = section {
                self.keep_section(section)?;
            }
        }
        place.map_or(Ok(()), |(at, inside)| self.keep(items, at, inside))
    }

    /// The paragraph above becomes the end of the section. When there is none, all of the section is gone, and only its
    /// headers stay for the next one, which can have none itself because it uses those.
    pub(super) fn keep_section(&mut self, section: String) -> Result<(), Refused> {
        let last = self.placed.iter().rposition(|it| it.kind != BlockKind::Hidden);
        if let Some(last) = last {
            let mut placed = self.placed.remove(last);
            if placed.kind != BlockKind::Paragraph {
                return Err(Refused::Section);
            }
            let paragraph = self.made(&mut placed)?;
            let is_free = paragraph.props.raw("sectPr").is_none();
            if is_free {
                paragraph.props.set("sectPr", Some(section.clone()));
            }
            self.placed.insert(last, placed);
            if is_free {
                return Ok(());
            }
        }
        self.sections.push((self.placed.len(), section));
        Ok(())
    }

    /// Keeps what belongs to other lines too, such as the end of a comment that begins above.
    pub(super) fn keep(
        &mut self,
        items: Vec<(Item, Option<Run>)>,
        at: usize,
        inside: Option<usize>,
    ) -> Result<(), Refused> {
        // Each item with its place, because tidying takes some away.
        let runs: Vec<Option<Run>> = items.iter().map(|(_, run)| run.clone()).collect();
        let numbered = items.into_iter().enumerate().map(|(at, (mut item, _))| {
            if let Item::Hidden { run: run @ Some(_), .. } = &mut item {
                *run = Some(at);
            }
            item
        });
        let mut in_runs = Vec::new();
        let mut place = at;
        for item in tidy(numbered.collect()) {
            match item {
                Item::Hidden { raw, run: None, .. } => {
                    let body = Body::Raw(raw, 0);
                    self.placed.insert(place, Placed { kind: BlockKind::Hidden, inside, body });
                    place += 1;
                }
                Item::Hidden { run: Some(at), .. } => in_runs.push((item, runs[at].clone())),
                _ => {}
            }
        }
        if in_runs.is_empty() {
            return Ok(());
        }
        match self.placed.iter().rposition(|it| it.kind != BlockKind::Hidden) {
            Some(last) if self.placed[last].kind == BlockKind::Paragraph => {
                let mut placed = self.placed.remove(last);
                attach(self.made(&mut placed)?, in_runs, false);
                self.placed.insert(last, placed);
            }
            _ => self.waiting.extend(in_runs),
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<String, Refused> {
        if !self.waiting.is_empty() {
            return Err(Refused::Lost("half of a field".into()));
        }
        let shown = self.placed.iter().filter(|it| it.kind != BlockKind::Hidden);
        let used: Vec<usize> = shown.flat_map(|it| path(&self.containers, it.inside)).collect();
        let mut xml = String::new();
        let mut open: Vec<usize> = Vec::new();
        let mut sections = std::mem::take(&mut self.sections).into_iter().peekable();
        let mut gone: Vec<String> = Vec::new();
        for (at, placed) in std::mem::take(&mut self.placed).into_iter().enumerate() {
            while let Some((_, section)) = sections.next_if(|(before, _)| *before <= at) {
                gone.push(section);
            }
            let mut path = path(&self.containers, placed.inside);
            let is_used = path.iter().take_while(|it| used.contains(it)).count();
            if is_used < path.len() {
                // Its table is gone.
                path.truncate(is_used);
                if matches!(&placed.body, Body::Raw(raw, _) if raw.trim().is_empty()) {
                    continue;
                }
            }
            let same = open.iter().zip(&path).take_while(|(a, b)| a == b).count();
            for container in open.drain(same..).rev() {
                xml.push_str(&self.containers[container].close);
            }
            for container in &path[same..] {
                xml.push_str(&self.containers[*container].open);
            }
            open = path;
            let mut part = match placed.body {
                Body::Raw(raw, _) => raw,
                Body::Made(paragraph) => paragraph.to_xml(&self.maker.prefix),
            };
            if !gone.is_empty() && part.contains("sectPr") {
                part = with_headers(&part, &std::mem::take(&mut gone))?;
            }
            xml.push_str(&part);
        }
        for container in open.into_iter().rev() {
            xml.push_str(&self.containers[container].close);
        }
        Ok(xml)
    }
}

/// Gives the section that ends in `xml` the headers and footers that it had from those before it.
fn with_headers(xml: &str, before: &[String]) -> Result<String, Unreadable> {
    replace(xml, "sectPr", |section| {
        let found = |xml: &str| -> Result<Vec<([String; 2], String)>, Unreadable> {
            let mut all = Vec::new();
            for name in ["headerReference", "footerReference"] {
                for it in find_all(xml, name)? {
                    let kind = attribute_of(&it.tag, "type").unwrap_or("default").to_string();
                    all.push(([name.into(), kind], it.raw.into()));
                }
            }
            Ok(all)
        };
        let mut has: Vec<_> = found(section.inner)?.into_iter().map(|(kind, _)| kind).collect();
        let mut added = String::new();
        // The last one counts.
        for old in before.iter().rev() {
            for (kind, raw) in found(old)? {
                if !has.contains(&kind) {
                    has.push(kind);
                    added.push_str(&raw);
                }
            }
        }
        Ok(Some(section.tag.clone().around(&(added + section.inner))))
    })
}

/// Puts hidden things with their runs at the start or the end of a paragraph.
pub(super) fn attach(paragraph: &mut Paragraph, hidden: Vec<(Item, Option<Run>)>, at_start: bool) {
    let mut items = Vec::new();
    for (mut item, of) in hidden {
        if let (Item::Hidden { run, .. }, Some(of)) = (&mut item, of) {
            paragraph.runs.push(of);
            *run = Some(paragraph.runs.len() - 1);
        }
        items.push(item);
    }
    let at = if at_start { 0 } else { paragraph.items.len() };
    paragraph.items.splice(at..at, items);
}
