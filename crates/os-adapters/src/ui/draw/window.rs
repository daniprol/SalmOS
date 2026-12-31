//! Windows: the frame, the title, and what the agent does with them.

use os_core::{IconName, UiNode};
use os_look::icons::APPS;
use os_look::skin::Fill;
use os_look::widgets::Title;

use super::Painter;
use crate::ui::icons::app_picture;
use crate::ui::layout::{Parts, Placed, ScreenLayout, ScrollArea};
use crate::ui::rect::Rect;

impl Painter<'_> {
    /// The first box is the frame. The others are cut at the round corners of the window.
    pub(super) fn window(&mut self, boxes: &[Placed], icon: IconName) {
        let Some((frame, content)) = boxes.split_first() else { return };
        let (UiNode::Window { title, .. }, Parts::Window(part)) = (&*frame.node, &frame.parts)
        else {
            return;
        };
        let icon = app_picture(icon);
        let hovered = self.view.hovered_title.as_ref();
        let mut marks = content.iter().filter_map(|placed| match placed.parts {
            Parts::TitleMark(star) => Some(star),
            _ => None,
        });
        let mark = marks.next();
        let strength = self.view.outlined.get(frame.window).copied();
        let outlined = self.outlined.get(frame.window).zip(strength);
        let marked = self.marks.words.get(frame.window).map(|it| (it.words.as_slice(), 1.0));
        let title = Title {
            text: title,
            icon,
            color: APPS.iter().position(|app| *app == icon).unwrap_or(title.len()),
            hovered: hovered.filter(|(window, _)| window == frame.window).map(|(_, act)| *act),
            mark: mark.map(Rect::into),
            news: outlined.map(|(it, strength)| (it.words.as_slice(), strength)).or(marked),
        };
        self.ui.window(frame.rect.into(), &part.boxes, title);
        if let Some(sign) = &part.sign {
            self.ui.window_sign(sign.place.into(), sign.picture, &sign.text, sign.text_w as f32);
        }
        self.ui.inside(part.below_title().into());
        self.boxes(content);
        self.marks_in(frame.window);
        self.moving_line(content);
        if let Some((outlined, strength)) = outlined {
            self.outlines(outlined, strength, (frame, part), content);
        }
        if let Some(area) = &part.scroll {
            self.scrollbar(area);
        }
        self.ui.canvas.unclip();
    }

    pub(super) fn scrollbar(&mut self, area: &ScrollArea) {
        let run = area.run.h.max(1) as f32;
        let start = (area.thumb.y - area.run.y) as f32 / run;
        self.ui.scrollbar(area.bar.into(), start, area.thumb.h as f32 / run);
    }

    /// The outline of the window that a request is about, and the spark of the one that the agent
    /// works on.
    pub(super) fn agent_marks(&mut self, layout: &ScreenLayout, frame: &Placed) {
        let Parts::Window(part) = &frame.parts else { return };
        let theme = self.ui.theme;
        let is_worked_on = layout.worked_on.contains(&frame.window);
        if layout.asked_about == Some(frame.window) || is_worked_on {
            let radii =
                theme.window.radius.map(|radius| if radius > 0.0 { radius + 2.0 } else { 0.0 });
            let ring = frame.rect.inset(-2).into();
            self.ui.canvas.ring(ring, radii, 2.0, &Fill::Solid(theme.agent));
        }
        if is_worked_on {
            // On the corner, so that it covers no title and no button.
            let side = theme.square(24.0);
            let corner = os_look::canvas::rect(
                (part.frame.right() - 10) as f32 - side,
                part.frame.y as f32 - side / 2.0,
                side,
                side,
            );
            self.ui.canvas.skin(corner, &theme.ask.normal.clone().round(side / 2.0));
            self.ui.icon("sparkles", corner, theme.on_agent);
        }
    }
}
