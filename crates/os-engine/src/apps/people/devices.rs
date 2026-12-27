//! The other computers of the person, on the page `You`.

use os_core::{Command, Message, SystemInfo, UiNode, tr};
use serde::Serialize;

use crate::apps::widgets::dim;

#[derive(Default, Serialize)]
pub struct Model {}

impl Model {
    pub fn update(&mut self, _msg: &Message, _system: &SystemInfo) -> Vec<Command> {
        Vec::new()
    }

    /// Whether it needs the whole page for something, such as adding a device.
    pub fn is_alone(&self) -> bool {
        false
    }

    pub fn view(&self, _system: &SystemInfo) -> Vec<UiNode> {
        vec![dim(tr("No other device yet."))]
    }
}
