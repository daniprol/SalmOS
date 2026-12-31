//! What a window shows when its app can't start, for example because of a mistake in
//! `notes.lua`. It holds on to what the app had in it, so the session is saved with all of it,
//! and the app is back at the first start that works.

use os_core::{
    App, AppState, Command, Message, OsError, SavedWindow, TextStyle, UiNode, tr, tr_with,
};
use serde_json::Value;

pub struct StandIn {
    app_id: String,
    state: AppState,
    problem: String,
}

impl StandIn {
    pub fn new(window: &SavedWindow, problem: &OsError) -> Self {
        let (app_id, state) = (window.app_id.clone(), window.state.clone());
        StandIn { app_id, state, problem: problem.to_string() }
    }
}

impl App for StandIn {
    fn id(&self) -> &str {
        &self.app_id
    }

    fn title(&self) -> &str {
        &self.app_id
    }

    fn state_json(&self) -> Value {
        self.state.model.clone()
    }

    fn available_messages(&self) -> Vec<String> {
        Vec::new()
    }

    fn update(&mut self, _: Message) -> Vec<Command> {
        Vec::new()
    }

    fn view(&self) -> UiNode {
        let line = |content: String, style| UiNode::text(content, style);
        let nothing_lost = tr("Nothing in this window is lost. It comes back when the app works: \
                            repair the app, and then start SalmOS again.");
        UiNode::Window {
            menus: Vec::new(),
            takes: Vec::new(),
            id: String::new(),
            title: self.app_id.clone(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            modal: false,
            flush: false,
            children: vec![
                line(
                    tr_with("This app can't start: {problem}", &[("problem", &self.problem)]),
                    TextStyle::Error,
                ),
                line(nothing_lost.into(), TextStyle::Normal),
            ],
        }
    }

    fn apply_lua_patch(&mut self, _: &str) -> Result<(), OsError> {
        Err(OsError::Denied(tr_with(
            "`{app}` can't start, so it can't change",
            &[("app", &self.app_id)],
        )))
    }

    fn snapshot(&self) -> AppState {
        self.state.clone()
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.state = state.clone();
        Ok(())
    }
}
