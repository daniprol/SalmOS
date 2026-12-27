//! A click on a cell while somebody writes a formula puts the name of the cell into it, and a drag the name of all
//! cells on its way.

use os_core::{Selection, Spot};

use super::part_of;
use super::sheet::Cells;
use crate::ui::events::{Controller, Scene};
use crate::ui::view_state::{Caret, Pointed, WidgetKey};

/// After these signs, a formula goes on with a value.
const BEFORE_A_VALUE: [char; 14] =
    ['=', '(', ',', ';', '+', '-', '*', '/', '^', '&', '<', '>', ':', '{'];

impl Controller {
    /// Returns whether the click was about the formula.
    pub(super) fn point_at_cell(&mut self, id: &WidgetKey, at: Spot, cells: &Cells) -> bool {
        let caret = self.view.caret;
        let Some(cell) = self.view.cell.as_mut().filter(|cell| cell.key == *id) else {
            return false;
        };
        if !cell.text.starts_with('=') || cell.at == at {
            return false;
        }
        // Another click right after the first one changes its mind.
        let pointed = cell.pointed.take().filter(|it| it.text == cell.text);
        // The caret can be further than the end.
        let letters = cell.text.chars().count();
        let (from, to) = (caret.position.min(letters), caret.anchor.min(letters));
        let (start, end) = (from.min(to), from.max(to));
        let before = cell.text.chars().take(start).filter(|sign| *sign != ' ').last();
        let place = match pointed {
            Some(pointed) => pointed.place,
            None if before.is_some_and(|sign| BEFORE_A_VALUE.contains(&sign)) => start..end,
            None => return false,
        };
        let Some(name) = cells.name(Selection::caret(at)) else { return false };
        self.write_name(at, place, &name);
        true
    }

    /// Returns whether the drag began with a click that was about a formula.
    pub(super) fn point_further(
        &mut self,
        id: &WidgetKey,
        mouse: (i32, i32),
        cells: &Cells,
        scene: Scene,
    ) -> bool {
        let cell = self.view.cell.as_ref().filter(|cell| cell.key == *id);
        let Some(pointed) = cell.and_then(|cell| cell.pointed.clone()) else { return false };
        let to = part_of(scene, id).map(|part| part.spot_at(mouse.0, mouse.1));
        let name = to.and_then(|to| cells.name(Selection { from: pointed.from, to }));
        if let Some(name) = name {
            self.write_name(pointed.from, pointed.place, &name);
        }
        true
    }

    fn write_name(&mut self, from: Spot, place: std::ops::Range<usize>, name: &str) {
        let Some(cell) = &mut self.view.cell else { return };
        let letters = |range: &mut dyn Iterator<Item = char>| range.collect::<String>();
        let before = letters(&mut cell.text.chars().take(place.start));
        let after = letters(&mut cell.text.chars().skip(place.end));
        cell.text = format!("{before}{name}{after}");
        // An arrow key would leave the cell otherwise.
        let position = place.start + name.chars().count();
        cell.pointed =
            Some(Pointed { from, place: place.start..position, text: cell.text.clone() });
        self.view.caret = Caret { position, anchor: position, scrolled_away: false };
    }
}
