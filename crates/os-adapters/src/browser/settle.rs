//! Waits until a page has loaded and is still, and listens to what Chromium says meanwhile.

use std::time::{Duration, Instant};

use os_core::{OsError, tr};
use serde_json::{Value, json};

use super::pipe::{CallError, Event};
use super::reader;
use super::tab::{ANSWER, LOAD, Tab};
use super::visit::{is_web, no_downloads};

/// How long a page that has loaded may go on fetching.
const REST: Duration = Duration::from_secs(3);

/// Is done when nothing was added to the page for half a second, or after three seconds.
const SETTLED: &str = "new Promise(done => {
  let timer;
  const finish = () => { watcher.disconnect(); done(); };
  const wait = () => { clearTimeout(timer); timer = setTimeout(finish, 500); };
  const watcher = new MutationObserver(wait);
  watcher.observe(document, { subtree: true, childList: true, characterData: true });
  setTimeout(finish, 3000);
  wait();
})";

impl Tab {
    /// Waits until the page has loaded and is still. A page that never is gets read as it is.
    pub fn settle(&mut self) -> Result<(), OsError> {
        let deadline = Instant::now() + LOAD;
        loop {
            self.close_new_window()?;
            self.wait_while(deadline, |tab| tab.loading)?;
            let rest = deadline.min(Instant::now() + REST);
            self.wait_while(rest, |tab| tab.busy)?;
            let settled = json!({ "expression": SETTLED, "awaitPromise": true });
            let result = self.pipe.call("Runtime.evaluate", settled, ANSWER);
            self.catch_up()?;
            if self.downloads {
                return Err(no_downloads());
            }
            match result {
                Err(CallError::Closed) => return Err(CallError::Closed.into()),
                // Another page came while we waited, or is on its way.
                Err(CallError::Refused(_)) if Instant::now() < deadline => {}
                _ if (self.loading || self.new_window.is_some()) && Instant::now() < deadline => {}
                _ => return Ok(()),
            }
        }
    }

    pub fn wait_while(
        &mut self,
        deadline: Instant,
        condition: fn(&Tab) -> bool,
    ) -> Result<(), OsError> {
        while condition(self) {
            match self.pipe.next_event(deadline) {
                Ok(event) => self.take(event)?,
                Err(CallError::TimedOut) => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Takes in the events that are here already.
    pub fn catch_up(&mut self) -> Result<(), OsError> {
        loop {
            match self.pipe.next_event(Instant::now()) {
                Ok(event) => self.take(event)?,
                Err(CallError::TimedOut) => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
    }

    pub fn take(&mut self, Event { method, params }: Event) -> Result<(), OsError> {
        let is_ours = params["frameId"] == self.main_frame.as_str();
        match method.as_str() {
            "Page.frameRequestedNavigation" | "Page.frameStartedNavigating"
                if is_ours && !is_same_document(&params) =>
            {
                self.loading = true;
            }
            "Page.frameStartedLoading" if is_ours => self.loading = true,
            "Page.frameStoppedLoading" if is_ours => self.loading = false,
            "Page.lifecycleEvent" if is_ours => match params["name"].as_str() {
                Some("init") => (self.busy, self.tools) = (true, Vec::new()),
                Some("networkAlmostIdle") => self.busy = false,
                _ => {}
            },
            "Page.windowOpen" if params["userGesture"] == true => {
                self.new_window =
                    params["url"].as_str().filter(|url| is_web(url)).map(String::from);
            }
            // The next picture only comes when this one is taken, so nothing piles up while nobody looks.
            "Page.screencastFrame" => {
                self.pipe
                    .tell("Page.screencastFrameAck", json!({ "sessionId": params["sessionId"] }))?;
                self.frame = params["data"].as_str().map(String::from);
            }
            "Browser.downloadWillBegin" => (self.downloads, self.loading) = (true, false),
            "WebMCP.toolsAdded" => {
                let tools = params["tools"].as_array().into_iter().flatten();
                let ours = tools.filter(|tool| tool["frameId"] == self.main_frame.as_str());
                self.tools.extend(ours.map(reader::tool));
            }
            "WebMCP.toolsRemoved" => {
                let removed = params["tools"].as_array().cloned().unwrap_or_default();
                self.tools.retain(|tool| removed.iter().all(|it| it["name"] != tool.name.as_str()));
            }
            "Inspector.targetCrashed" => {
                self.alive = false;
                return Err(OsError::Web(tr("The page has crashed. Open it again").into()));
            }
            _ => {}
        }
        Ok(())
    }
}

fn is_same_document(params: &Value) -> bool {
    params["navigationType"].as_str().is_some_and(|kind| kind.contains("ameDocument"))
}
