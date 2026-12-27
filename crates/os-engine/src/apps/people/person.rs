//! The page with the people that the person knows.

use os_core::{UiNode, tr};

use crate::apps::widgets::dim;

pub fn view() -> Vec<UiNode> {
    vec![dim(tr("Nobody yet."))]
}
