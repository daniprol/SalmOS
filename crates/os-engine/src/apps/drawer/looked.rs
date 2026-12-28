//! Two short lists about an app from somebody else: what it may do, and who looked at this version of it. They
//! stand side by side where there is room.

use os_core::{IconName, May, PackageSource, ServiceInfo, TextStyle, UiNode, tr, tr_with};

use super::Drawer;
use super::mine::titled;
use super::page::MAX_VERSION;
use super::reviewed::Subject;
use crate::apps::app_words::{Permission, permissions};
use crate::apps::widgets::{dim, noted_list, shorten, spaced, text};
use crate::question::visible;

/// How many letters fit into a row beside the other list, in a window of the usual size: at its right end,
/// and in all of it.
const MAX_NOTE: usize = 22;
const MAX_ROW: usize = 43;

impl Drawer {
    /// SalmOS and the person's agent, what each found, and what the person can do about it. `source` is `None`
    /// when somebody changed the app here, because the mark is not for that.
    pub fn who_looked(
        &self,
        version: &str,
        source: Option<&PackageSource>,
        app: &Subject,
        check: Option<UiNode>,
    ) -> UiNode {
        let mark = source.and_then(|source| self.about_mark(source));
        let mark = mark.map(|note| (IconName::Salmos, "SalmOS".into(), note));
        let review = (IconName::Agent, tr("Your agent").into(), self.about_review(app));
        let mut parts = vec![noted_list(mark.into_iter().chain([review]))];
        parts.extend(check);
        parts.extend(self.review_buttons(app));
        if version.is_empty() {
            return titled(tr("Who looked at it"), parts);
        }
        let number = shorten(&visible(version), MAX_VERSION);
        titled(&tr_with("Who looked at version {number}", &[("number", &number)]), parts)
    }
}

/// Everything that an app may do and where. Nothing is ever cut off: what is too long for a row gets lines of
/// its own.
pub fn what_it_may_do(may: &May, services: &[ServiceInfo]) -> UiNode {
    let keeps = tr("SalmOS keeps it to this list, also after an update.");
    let lines = permissions(may, services);
    if lines.iter().all(|line| line.words.is_empty()) {
        let none = [(IconName::Folder, tr("Files")), (IconName::Globe, tr("Websites"))];
        let rows = none.map(|(icon, what)| (icon, what.into(), tr("none").into()));
        let words = dim(tr("It can't reach anything outside of its window."));
        return titled(tr("What it may do"), vec![noted_list(rows), words]);
    }
    let rows: Vec<_> = lines.iter().map(in_a_row).collect();
    let longest = |length: fn(&(IconName, String, String)) -> usize| rows.iter().map(length).max();
    let what = longest(|(_, what, _)| what.chars().count()).unwrap_or(0);
    let note = longest(|(_, _, note)| note.chars().count()).unwrap_or(0);
    let parts = if note <= MAX_NOTE && what + note <= MAX_ROW {
        let mut words = keeps.to_string();
        if lines.iter().any(|line| line.is_free) {
            words = format!("{words} {}", tr("It doesn't ask you each time."));
        }
        vec![noted_list(rows), dim(words)]
    } else {
        let full =
            |line: Permission| spaced(2, vec![text(line.what, TextStyle::Normal), dim(line.limit)]);
        let children = lines.into_iter().map(full).collect();
        vec![UiNode::Group { label: String::new(), children }, dim(keeps)]
    };
    titled(tr("What it may do"), parts)
}

fn in_a_row(line: &Permission) -> (IconName, String, String) {
    let (what, note) = line.brief.clone().unwrap_or((line.what.clone(), line.limit.clone()));
    (line.icon, what, note)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn part(words: &[&str]) -> String {
        let may: May = serde_json::from_value(json!(words)).unwrap();
        json!(what_it_may_do(&may, &[])).to_string()
    }

    #[test]
    fn short_permissions_are_rows_and_long_ones_keep_every_word() {
        let weather = part(&["fs_read", "folder:notes", "site:api.open-meteo.com"]);
        assert!(weather.contains(r#""notes":["only in notes","api.open-meteo.com"]"#), "{weather}");
        assert!(weather.contains("It doesn't ask you each time."), "{weather}");

        let shell = part(&["shell"]);
        assert!(!shell.contains("It doesn't ask you each time."), "{shell}");

        let site = "a-very-long-name-of-a-website.example.com";
        let long = part(&[&format!("site:{site}")]);
        assert!(!long.contains(r#""type":"list""#), "a row would cut it off: {long}");
        assert!(long.contains(&format!("only from {site}, without a question each time")));

        assert!(part(&[]).contains(r#""items":["Files","Websites"],"#));
    }
}
