//! Clicks and typing. The page gets the same events as from a person with a screen reader.

use os_core::page::{FieldValue, Filled, PageOption};
use os_core::{OsError, tr};
use serde_json::{Value, json};

use super::pipe::CallError;
use super::reader;
use super::tab::{ANSWER, Tab, text};

/// A link that wants a new window opens in this one, because there is no other.
const CLICK: &str = "function () {
  const link = this.closest?.('a[target], form[target]');
  if (link) link.target = '_self';
  this.click();
}";

const ADDRESS: &str = "function () { return this.closest?.('a[href], area[href]')?.href }";

/// Whether a click there would arrive, or something else is in front.
const IS_THERE: &str = "function (x, y) {
  const top = document.elementFromPoint(x, y);
  return Boolean(top) && this.contains(top);
}";

/// Writes past the frameworks that watch `value`, and tells them with the usual events.
const WRITE: &str = "function (text) {
  if (this.type === 'password') return 'secret';
  if (this.isContentEditable) {
    this.textContent = text;
  } else {
    const kind = this instanceof HTMLTextAreaElement ? HTMLTextAreaElement : HTMLInputElement;
    Object.getOwnPropertyDescriptor(kind.prototype, 'value').set.call(this, text);
  }
  this.dispatchEvent(new Event('input', { bubbles: true }));
  this.dispatchEvent(new Event('change', { bubbles: true }));
}";

const CHECK: &str = "function (on) {
  const now = this.checked ?? this.getAttribute('aria-checked') === 'true';
  if (now !== on) this.click();
}";

const CHOOSE: &str = "function () {
  const list = this.closest('select');
  if (!list) return this.click();
  this.selected = true;
  list.dispatchEvent(new Event('input', { bubbles: true }));
  list.dispatchEvent(new Event('change', { bubbles: true }));
}";

impl Tab {
    pub fn click(&mut self, node: u64) -> Result<(), OsError> {
        self.run_on(node, CLICK, json!([])).map(drop)
    }

    /// Presses a button with the mouse, like a person. When something covers the button, or it has no
    /// place, it gets a click all the same, because somebody chose it by its name.
    pub fn press(&mut self, button: &PageOption) -> Result<(), OsError> {
        self.check_name(button)?;
        match self.place_of(button.node)? {
            Some(place) => {
                self.mouse_down(place, 1)?;
                self.mouse_up(place)
            }
            None => self.click(button.node),
        }
    }

    /// Between the question to the person and this moment, the page can have given the button another
    /// meaning, such as another price.
    fn check_name(&mut self, button: &PageOption) -> Result<(), OsError> {
        let node = json!({ "backendNodeId": button.node, "fetchRelatives": false });
        let tree = self.pipe.call("Accessibility.getPartialAXTree", node, ANSWER);
        let name = tree.map_err(gone)?["nodes"][0]["name"]["value"].take();
        if reader::is_name(&button.label, name.as_str().unwrap_or_default()) {
            return Ok(());
        }
        Err(OsError::Web(tr("The page has changed since you saw it. Reload it").into()))
    }

    /// The middle of an element on the screen, unless a click would not arrive there.
    fn place_of(&mut self, node: u64) -> Result<Option<(i32, i32)>, OsError> {
        let element = json!({ "backendNodeId": node });
        let shown = self.pipe.call("DOM.scrollIntoViewIfNeeded", element.clone(), ANSWER);
        let quads = shown.and_then(|_| self.pipe.call("DOM.getContentQuads", element, ANSWER));
        let quads = match quads {
            Ok(quads) => quads,
            Err(CallError::Refused(_)) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let corners: Vec<f64> =
            quads["quads"][0].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        let &[left, top, _, _, right, bottom, ..] = &corners[..] else { return Ok(None) };
        let (x, y) = (((left + right) / 2.0) as i32, ((top + bottom) / 2.0) as i32);
        let is_there = self.run_on(node, IS_THERE, json!([{ "value": x }, { "value": y }]))?;
        Ok((is_there["result"]["value"] == true).then_some((x, y)))
    }

    /// Where a link leads. It comes from the page and not from whoever wants to go there, because
    /// an address that somebody else made could carry something out of this computer.
    pub fn address_of(&mut self, node: u64) -> Result<String, OsError> {
        let result = self.run_on(node, ADDRESS, json!([]))?;
        Ok(text(&result["result"]["value"]))
    }

    pub fn fill(&mut self, field: &Filled) -> Result<(), OsError> {
        let (script, arguments) = match &field.value {
            FieldValue::Text(text) => (WRITE, json!([{ "value": text }])),
            FieldValue::Checked(on) => (CHECK, json!([{ "value": on }])),
            FieldValue::Chosen(_) => (CHOOSE, json!([])),
        };
        let result = self.run_on(field.node, script, arguments)?;
        if result["result"]["value"] == "secret" {
            return Err(OsError::Web(
                tr("Type a password in the picture of the page, where nothing remembers it").into(),
            ));
        }
        Ok(())
    }

    /// Presses Enter in a field, which sends most forms.
    pub fn press_enter(&mut self, node: u64) -> Result<(), OsError> {
        let focus = self.pipe.call("DOM.focus", json!({ "backendNodeId": node }), ANSWER);
        focus.map_err(gone)?;
        self.key(json!({ "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13 }), "\r")
    }

    /// Runs a function with the element as `this`.
    fn run_on(&mut self, node: u64, function: &str, arguments: Value) -> Result<Value, OsError> {
        let element = self.pipe.call("DOM.resolveNode", json!({ "backendNodeId": node }), ANSWER);
        let element = element.map_err(gone)?;
        let call = json!({
            "functionDeclaration": function,
            "objectId": element["object"]["objectId"],
            "arguments": arguments,
            "returnByValue": true,
            "userGesture": true,
        });
        match self.pipe.call("Runtime.callFunctionOn", call, ANSWER) {
            Ok(result) => Ok(result),
            // The click worked so well that the page is gone.
            Err(CallError::Refused(_)) => Ok(Value::Null),
            Err(error) => Err(error.into()),
        }
    }
}

/// No error has words of the page in it: the agent gets errors as a part of its request.
fn gone(error: CallError) -> OsError {
    match error {
        CallError::Refused(_) => {
            OsError::Web(tr("That is not on the page anymore. Reload the page").into())
        }
        error => error.into(),
    }
}
