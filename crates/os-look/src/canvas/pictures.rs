//! Pictures on the paper.

use std::hash::Hash;
use std::sync::Arc;

use vello_cpu::kurbo::{Affine, Rect as KRect};
use vello_cpu::peniko::{ImageAlphaType, ImageQuality, ImageSampler};
use vello_cpu::{Image, ImageSource, PixelMetadata, Pixmap};

use super::{Canvas, Rect};

impl Canvas {
    /// Pixels at a whole number of screen pixels each.
    pub fn picture(&mut self, r: Rect, w: u16, h: u16, rgba: &[u8], smooth: bool) {
        let k = self.snap(r);
        if self.changed.wants("pixels", k, |it| (rgba, w, h, smooth).hash(it)) {
            let metadata = PixelMetadata::new(ImageAlphaType::Alpha, true);
            let picture = Pixmap::from_parts(rgba.to_vec(), w, h, metadata);
            self.fill_with(k, &Arc::new(picture), whole(w, h), smooth);
        }
    }

    /// Something that was drawn before.
    pub fn stamp(&mut self, r: Rect, picture: &Arc<Pixmap>, smooth: bool) {
        let k = self.snap(r);
        if self.changed.wants_picture(k, picture, smooth) {
            self.fill_with(k, picture, whole(picture.width(), picture.height()), smooth);
        }
    }

    /// Fills `k` with a part of the picture. Both are in pixels, those of the screen and of the picture.
    pub(super) fn fill_with(&mut self, k: KRect, picture: &Arc<Pixmap>, part: KRect, smooth: bool) {
        self.ctx.set_paint(Image {
            image: ImageSource::Pixmap(picture.clone()),
            sampler: ImageSampler {
                quality: if smooth { ImageQuality::Medium } else { ImageQuality::Low },
                ..Default::default()
            },
        });
        self.ctx.set_paint_transform(
            Affine::translate((k.x0, k.y0))
                * Affine::scale_non_uniform(k.width() / part.width(), k.height() / part.height())
                * Affine::translate((-part.x0, -part.y0)),
        );
        self.ctx.fill_rect(&k);
        self.ctx.reset_paint_transform();
    }
}

fn whole(w: u16, h: u16) -> KRect {
    KRect::new(0., 0., w.into(), h.into())
}
