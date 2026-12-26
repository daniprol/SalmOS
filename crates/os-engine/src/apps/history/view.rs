//! What History shows: the toolbar with the slider, and the steps beside what one of them changed.

use os_core::{ButtonKind, IconName, SystemInfo, UiNode, tr, tr_with};

use super::{Comparison, EVENTS, History, Moment, current, moments};
use crate::apps::widgets::{dim, input, page, row, scroll, split, table};

impl History {
    pub(super) fn default_view(&self) -> UiNode {
        let moments = moments(&self.system);
        let toolbar = self.toolbar(&moments);
        let content = if self.model.tab == EVENTS { self.events() } else { self.steps(&moments) };
        page(tr("History"), 820, 500, [vec![toolbar], content].concat())
    }

    fn toolbar(&self, moments: &[Moment]) -> UiNode {
        if let Some(words) = &self.model.words {
            return row(vec![
                input("find", words, tr("What happened")),
                UiNode::icon_button("search", IconName::Close, tr("Close the search"), true),
            ]);
        }
        let SystemInfo { changes, position, .. } = &self.system;
        let now = current(moments, &self.system);
        let is_past = *position < changes.len();
        let mut children = vec![
            UiNode::icon_button("undo", IconName::Undo, tr("Undo"), *position > 0),
            UiNode::icon_button("redo", IconName::Redo, tr("Redo"), is_past),
        ];
        if moments.len() > 1 {
            children.push(UiNode::Slider {
                id: "at".into(),
                value: now as f64,
                min: 0.0,
                max: (moments.len() - 1) as f64,
                step: 1.0,
            });
        }
        children.push(dim(match moments[now].at_ms {
            _ if !is_past => tr("The desktop now").into(),
            Some(at_ms) => tr_with("The desktop at {time}", &[("time", &self.time(at_ms))]),
            None => tr("The desktop at the beginning").into(),
        }));
        if is_past {
            children.push(UiNode::button("now", tr("Back to now"), ButtonKind::Primary));
        }
        children.extend([
            UiNode::icon_button("search", IconName::Search, tr("Search in the history"), true),
            switch(
                "by_agent",
                IconName::Agent,
                tr("Only the steps of the agent"),
                self.model.by_agent,
            ),
            switch(
                "tab",
                IconName::Menu,
                tr("Every event, for the curious"),
                self.model.tab == EVENTS,
            ),
        ]);
        row(children)
    }

    /// Newest first. Those above the moment where the desktop is were undone.
    fn steps(&self, moments: &[Moment]) -> Vec<UiNode> {
        let now = current(moments, &self.system);
        let part = self.selected_part().unwrap_or_default();
        let shown = || moments.iter().enumerate().rev().filter(|(_, moment)| self.shows(moment));
        let line = |(index, moment): (usize, &Moment)| {
            let undone = if index > now { tr("(undone)") } else { "" };
            // The picture shows already that it was the agent.
            let what = if moment.is_by_agent() {
                moment.label.clone()
            } else {
                moment.for_tip(usize::MAX)
            };
            let time = moment.at_ms.map_or(String::new(), |at_ms| self.time(at_ms));
            vec![format!("{what} {undone}").trim_end().into(), time]
        };
        let icon = |(_, moment): (usize, &Moment)| {
            if moment.is_by_agent() { IconName::Agent } else { self.icon_of(&moment.label) }
        };
        let rows: Vec<_> = shown().map(line).collect();
        let icons = shown().map(icon).collect();
        let selected = shown().position(|(_, moment)| moment.position == part.1);
        let story = match shown().nth(selected.unwrap_or_default()) {
            None => tr("Nothing found").into(),
            Some(_) if selected.is_none() => tr("Click a step to go back to that moment").into(),
            Some((_, moment)) => moment.story(self.system.work.now_ms),
        };
        let list = table("travel", &[tr("Step"), tr("Time")], rows, icons, selected);
        let Comparison { part: compared, lines } = &self.comparison;
        let content = if *compared == part && !lines.is_empty() {
            let id = format!("changes:{}-{}", part.0, part.1);
            split(0.42, list, scroll(&id, vec![UiNode::Diff { lines: lines.clone() }]))
        } else {
            list
        };
        vec![content, dim(story)]
    }
}

/// A button that stays pressed.
fn switch(id: &str, icon: IconName, tip: &str, is_on: bool) -> UiNode {
    let mut switch = UiNode::icon_button(id, icon, tip, true);
    if let UiNode::Button { active, .. } = &mut switch {
        *active = is_on;
    }
    switch
}
