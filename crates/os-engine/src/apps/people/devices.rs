//! The page with the other computers of the person.

use os_core::{UiNode, tr};

use crate::apps::widgets::dim;

pub fn view() -> Vec<UiNode> {
    vec![dim(tr("No other device yet."))]
}
