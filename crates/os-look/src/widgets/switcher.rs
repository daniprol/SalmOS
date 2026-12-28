//! The window switcher in the middle of the screen, and combinations of keys such as Ctrl K.

use super::*;

const TILE_W: f32 = 112.;
const TILE_H: f32 = 92.;
const TILE_ICON: f32 = 48.;
/// The height of the name in a tile.
const NAME_H: f32 = 20.;
/// Between the tiles, and around them.
const TILE_GAP: f32 = 4.;
const AROUND: f32 = 12.;
/// Between the caps of a combination.
const CAP_GAP: f32 = 3.;

/// The switcher for this many windows, and the place of each. With many windows there are more rows.
pub fn switcher_boxes(t: &Theme, w: f32, h: f32, count: usize) -> (Rect, Vec<Rect>) {
    let (tile_w, tile_h) = (t.text_size(TILE_W), TILE_H - NAME_H + t.text_size(NAME_H));
    let room = w - AROUND * 4. + TILE_GAP;
    let columns = ((room / (tile_w + TILE_GAP)) as usize).clamp(1, count.max(1));
    let rows = count.max(1).div_ceil(columns);
    let size = |n: usize, tile: f32| n as f32 * (tile + TILE_GAP) - TILE_GAP + AROUND * 2.;
    let (ground_w, ground_h) = (size(columns, tile_w), size(rows, tile_h));
    let ground =
        rect(((w - ground_w) / 2.).round(), ((h - ground_h) / 2.).round(), ground_w, ground_h);
    let tile = |index: usize| {
        let (column, row) = ((index % columns) as f32, (index / columns) as f32);
        let x = ground.x + AROUND + column * (tile_w + TILE_GAP);
        rect(x, ground.y + AROUND + row * (tile_h + TILE_GAP), tile_w, tile_h)
    };
    (ground, (0..count).map(tile).collect())
}

impl Theme {
    /// The caps of a combination, such as `["Ctrl", "K"]`. They are [`Theme::key_h`] high.
    pub fn keys_w(&self, keys: &[&str]) -> f32 {
        let caps: f32 = keys.iter().map(|key| self.cap_w(key) + CAP_GAP).sum();
        (caps - CAP_GAP).max(0.)
    }

    /// The colour of a chosen row, with the corners of the switcher around it.
    fn chosen_tile(&self) -> Skin {
        let look = self.select.clone();
        match self.family {
            // A chosen row is only a little grey there, which is too weak for a whole tile.
            Family::Shadcn => look.round(8.).line(2., self.accent),
            Family::Mac => look.round(6.),
            Family::Xfce => look.round(4.),
            Family::Manga => look.round(10.),
            _ => look,
        }
    }

    /// A single letter is on a square.
    fn cap_w(&self, key: &str) -> f32 {
        self.key_w(key).max(self.key_h())
    }
}

impl Ui<'_> {
    pub fn switcher(&mut self, r: Rect) {
        self.canvas.skin(r, &self.theme.agent_box);
    }

    /// A window in the switcher. The person lets go of the key on the `chosen` one.
    pub fn switcher_tile(&mut self, r: Rect, icon: &str, title: &str, chosen: bool) {
        let t = self.theme;
        let look = if chosen { &t.chosen_tile() } else { &t.agent_box };
        if chosen {
            self.canvas.skin(r, look);
        }
        let x = (r.x + (r.w - TILE_ICON) / 2.).round();
        self.small_picture(icon, x, r.y + 10., TILE_ICON, Some(look));
        let name = rect(r.x + 6., r.y + 64., r.w - 12., t.text_size(NAME_H));
        self.canvas.label_cut(name, title, t.body, look.ink, 0.5);
    }

    /// A combination of keys. It starts at the left of `r` and is in the middle of its height.
    pub fn keys(&mut self, r: Rect, keys: &[&str]) {
        let h = self.theme.key_h();
        let mut cap = rect(r.x, (r.y + (r.h - h) / 2.).round(), 0., h);
        for key in keys {
            cap.w = self.theme.cap_w(key);
            self.key(cap, key);
            cap.x = cap.right() + CAP_GAP;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switcher_stays_on_the_screen_with_many_windows() {
        for count in [1, 3, 9, 30] {
            let (ground, tiles) = switcher_boxes(&all()[0], 1280., 720., count);
            assert_eq!(tiles.len(), count);
            assert!(ground.x >= 0. && ground.right() <= 1280. && ground.y >= 0.);
            let is_inside = |tile: &Rect| {
                ground.contains(tile.x, tile.y) && ground.contains(tile.right(), tile.bottom())
            };
            assert!(tiles.iter().all(is_inside), "{count}");
        }
    }
}
