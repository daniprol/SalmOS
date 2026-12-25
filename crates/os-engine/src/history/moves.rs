//! What happens to a position in the history that somebody remembers, such as where YOLO began.

use super::History;

#[derive(Clone, Copy)]
pub(crate) struct Moves {
    /// Everything after this position was undone, and something new is there now.
    ended_at: usize,
    /// So many of the oldest changes are forgotten.
    forgotten: usize,
}

impl Moves {
    /// Where a position is now.
    pub fn follow(self, position: usize) -> usize {
        position.min(self.ended_at).saturating_sub(self.forgotten)
    }
}

impl History {
    pub(super) fn add_moves(&mut self, ended_at: usize, forgotten: usize) {
        let old = self.moves.unwrap_or(Moves { ended_at: usize::MAX, forgotten: 0 });
        let ended_at = old.ended_at.min(ended_at.saturating_add(old.forgotten));
        self.moves = Some(Moves { ended_at, forgotten: old.forgotten + forgotten });
    }

    /// How positions have moved since the last call. `None` when all are where they were.
    pub(crate) fn take_moves(&mut self) -> Option<Moves> {
        self.moves.take()
    }
}
