//! Usage: what the agent used today and this month, what that probably cost, and how much of the
//! limits is left. The numbers come from [`os_core::UsageReport`].

mod view;

pub(super) use view::{money, short};

use os_core::{
    App, AppState, Capability, Command, Message, OsError, Period, SystemInfo, UiNode, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::settings::AGENT;
use super::widgets::{send, send_to};
use super::{SETTINGS_ID, USAGE_ID, patches_only};
use crate::lua::LuaHooks;

#[derive(Default)]
pub struct Usage {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// Whether everything below the limits is about the month, and not about today.
    month: bool,
    /// The window that was chosen in the table, by its id.
    window: Option<String>,
}

impl App for Usage {
    fn id(&self) -> &str {
        USAGE_ID
    }

    fn title(&self) -> &str {
        tr("Usage")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["period", "window", "pause", "stop", "limits"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        match msg.msg_type.as_str() {
            "period" => self.model.month = msg.index("index") == Some(1),
            "window" => {
                let row = msg.index("index").and_then(|index| self.period().windows.get(index));
                self.model.window = row.map(|(id, _)| id.clone());
            }
            "pause" if self.system.work.paused.is_some() => {
                return vec![send("os.resume_agent", json!({}))];
            }
            "pause" => return vec![send("os.pause_agent", json!({}))],
            "stop" => {
                let stop = |id: &String| send_to(id, "os.cancel", json!({}));
                return self.model.window.iter().map(stop).collect();
            }
            // The day makes the permission end by itself.
            "go_on" => {
                let day = &self.system.usage.day;
                return vec![send("os.setting", json!({ "key": "budget.go_on", "value": day }))];
            }
            "limits" => {
                let show = json!({ "msg_type": "tab", "payload": { "index": AGENT } });
                let open = json!({ "app": SETTINGS_ID, "reuse": true, "message": show });
                return vec![send("os.open", open)];
            }
            _ => {}
        }
        Vec::new()
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.default_view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.default_view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop]
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
    }
}

impl Usage {
    fn period(&self) -> &Period {
        if self.model.month { &self.system.usage.month } else { &self.system.usage.today }
    }

    fn default_view(&self) -> UiNode {
        view::window(&self.system, self.period(), self.model.month, self.model.window.as_deref())
    }
}
