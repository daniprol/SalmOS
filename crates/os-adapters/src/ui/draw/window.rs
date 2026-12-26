//! Windows: the frame, the title, and what the agent does with them.

use os_core::{IconName, UiNode, to_translate, tr};
use os_look::icons::APPS;
use os_look::skin::Fill;
use os_look::widgets::Title;

use super::Painter;
use crate::ui::icons::app_picture;
use crate::ui::layout::{Parts, Placed, ScreenLayout, ScrollArea};

const TRIAL: &str = to_translate("Trial with practice files. Yours are out of reach");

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
        let title = Title {
            text: title,
            icon,
            color: APPS.iter().position(|app| *app == icon).unwrap_or(title.len()),
            hovered: hovered.filter(|(window, _)| window == frame.window).map(|(_, act)| *act),
        };
        self.ui.window(frame.rect.into(), &part.boxes, title);
        if let Some(sign) = part.trial {
            self.ui.trial(sign.into(), tr(TRIAL));
        }
        self.ui.inside(part.content.into());
        self.boxes(content);
        if let Some(area) = &part.scroll {
            self.scrollbar(area);
        }
        self.ui.c.unclip();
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
        let theme = self.ui.t;
        let is_worked_on = layout.worked_on.contains(&frame.window);
        if layout.asked_about == Some(frame.window) || is_worked_on {
            let radii =
                theme.window.radius.map(|radius| if radius > 0.0 { radius + 2.0 } else { 0.0 });
            let ring = frame.rect.inset(-2).into();
            self.ui.c.ring(ring, radii, 2.0, &Fill::Solid(theme.agent));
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
            self.ui.c.skin(corner, &theme.ask.normal.clone().round(side / 2.0));
            self.ui.icon("sparkles", corner, theme.on_agent);
        }
    }
}
