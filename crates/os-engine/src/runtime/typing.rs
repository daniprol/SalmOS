//! Two people in the same input, see [`os_core::typing`].

use os_core::{Message, UiNode, WAS, merged};
use serde_json::{Value, json};

use super::Runtime;

impl Runtime {
    /// Puts what somebody typed into the text that the input has now. Somebody else may have changed it
    /// since the first one saw it.
    pub(super) fn merge_typing(&self, message: &mut Message) {
        // The host puts it together, and needs to know what the text was.
        if self.is_visit(&message.window_id) {
            return;
        }
        let Some(fields) = message.payload.as_object_mut() else { return };
        let Some(Value::String(was)) = fields.remove(WAS) else { return };
        let Some(typed) = message.text("value") else { return };
        let Some(view) = self.app(&message.window_id).map(|app| app.view()) else { return };
        let widget = match message.text("arg") {
            Some(arg) => format!("{}:{arg}", message.msg_type),
            None => message.msg_type.clone(),
        };
        if let Some(UiNode::Input { value, own: false, .. }) = view.find(&widget)
            && *value != was
        {
            message.payload["value"] = json!(merged(&was, typed, value));
        }
    }
}
