//! What the person does on the picture of a page. The page gets the same events as from a mouse and a
//! keyboard. Nothing in here may write down what was typed.

use os_core::page::Touch;
use os_core::{Keys, OsError};
use serde_json::{Value, json};

use super::pipe::CallError;
use super::tab::{ANSWER, Tab};

/// A window can be small or large, but a page needs some space.
pub const SMALLEST: u32 = 200;
pub const LARGEST: u32 = 4_000;

/// The names of Chromium for our keys, with the number that Windows gave them.
const KEYS: [(&str, &str, u32); 14] = [
    ("enter", "Enter", 13),
    ("escape", "Escape", 27),
    ("tab", "Tab", 9),
    ("backspace", "Backspace", 8),
    ("delete", "Delete", 46),
    ("left", "ArrowLeft", 37),
    ("up", "ArrowUp", 38),
    ("right", "ArrowRight", 39),
    ("down", "ArrowDown", 40),
    ("home", "Home", 36),
    ("end", "End", 35),
    ("pageup", "PageUp", 33),
    ("pagedown", "PageDown", 34),
    ("space", " ", 32),
];

/// What these keys do in a text, pressed with Ctrl. Without a window, Chromium has to be told.
const COMMANDS: [(&str, &str); 4] =
    [("a", "selectAll"), ("c", "copy"), ("x", "cut"), ("z", "undo")];

impl Tab {
    pub fn touch(&mut self, touch: &Touch) -> Result<(), OsError> {
        self.typed_by_hand |= matches!(touch, Touch::Text(_) | Touch::Key(_));
        // The person touches the pixels of the picture.
        let scale = i32::from(self.scale.max(1));
        let at = |x: &i32, y: &i32| (x * 100 / scale, y * 100 / scale);
        match touch {
            Touch::Press { x, y, clicks } => self.mouse_down(at(x, y), *clicks),
            Touch::Drag { x, y } => {
                self.mouse("mouseMoved", at(x, y), json!({ "button": "left", "buttons": 1 }))
            }
            Touch::Release { x, y } => self.mouse_up(at(x, y)),
            Touch::Wheel { x, y, dy } => {
                self.mouse("mouseWheel", at(x, y), json!({ "deltaX": 0, "deltaY": dy }))
            }
            Touch::Text(text) => self.type_text(text),
            Touch::Key(keys) => self.press_keys(keys),
            Touch::Size { w, h } => {
                self.size = (*w, *h);
                self.tell_size()
            }
        }
    }

    /// The person can choose another scale at any time.
    pub fn set_scale(&mut self, scale: u16) -> Result<(), OsError> {
        if self.scale == scale {
            return Ok(());
        }
        self.scale = scale;
        self.tell_size()
    }

    /// The page arranges itself for a window of its size, and draws itself for the pixels of the screen.
    pub fn tell_size(&mut self) -> Result<(), OsError> {
        let (w, h) = self.size;
        let size = json!({
            "width": w.clamp(SMALLEST, LARGEST),
            "height": h.clamp(SMALLEST, LARGEST),
            "deviceScaleFactor": f32::from(self.scale) / 100.0,
            // Otherwise the page believes that the screen is as small as a phone at a large scale.
            "screenWidth": w.clamp(SMALLEST, LARGEST),
            "screenHeight": h.clamp(SMALLEST, LARGEST),
            "mobile": false,
        });
        self.send_event("Emulation.setDeviceMetricsOverride", size)
    }

    pub fn mouse_down(&mut self, place: (i32, i32), clicks: u8) -> Result<(), OsError> {
        self.mouse("mouseMoved", place, json!({}))?;
        self.mouse("mousePressed", place, json!({ "button": "left", "clickCount": clicks }))
    }

    pub fn mouse_up(&mut self, place: (i32, i32)) -> Result<(), OsError> {
        self.mouse("mouseReleased", place, json!({ "button": "left", "clickCount": 1 }))
    }

    fn mouse(&mut self, kind: &str, (x, y): (i32, i32), more: Value) -> Result<(), OsError> {
        let mut event = json!({ "type": kind, "x": x, "y": y });
        if let (Some(event), Value::Object(more)) = (event.as_object_mut(), more) {
            event.extend(more);
        }
        self.send_event("Input.dispatchMouseEvent", event)
    }

    /// One letter is a key, so that the page can react to it. More of them were pasted.
    fn type_text(&mut self, text: &str) -> Result<(), OsError> {
        let mut letters = text.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else {
            return self.send_event("Input.insertText", json!({ "text": text }));
        };
        let code = if letter.is_ascii_alphanumeric() || letter == ' ' {
            u32::from(letter.to_ascii_uppercase())
        } else {
            0
        };
        self.key(json!({ "key": text, "windowsVirtualKeyCode": code }), text)
    }

    fn press_keys(&mut self, keys: &Keys) -> Result<(), OsError> {
        let known = KEYS.iter().find(|(name, ..)| *name == keys.key);
        let (key, code) = match known {
            Some((_, key, code)) => (*key, *code),
            None => {
                (&*keys.key, keys.key.bytes().next().map_or(0, |it| it.to_ascii_uppercase().into()))
            }
        };
        let held = [(keys.alt, 1), (keys.ctrl, 2), (keys.meta, 4), (keys.shift, 8)];
        let modifiers: u32 = held.iter().filter(|(is_held, _)| *is_held).map(|(_, bit)| bit).sum();
        let commands: Vec<&str> = COMMANDS
            .iter()
            .filter(|(letter, _)| keys.ctrl && *letter == keys.key)
            .map(|(_, command)| *command)
            .collect();
        let text = if key == "Enter" { "\r" } else { "" };
        let event = json!({
            "key": key, "code": if key == " " { "Space" } else { key }, "commands": commands,
            "windowsVirtualKeyCode": code, "modifiers": modifiers,
        });
        self.key(event, text)
    }

    /// Presses a key and lets it go.
    pub fn key(&mut self, mut event: Value, text: &str) -> Result<(), OsError> {
        for (kind, text) in [("keyDown", text), ("keyUp", "")] {
            (event["type"], event["text"]) = (json!(kind), json!(text));
            self.send_event("Input.dispatchKeyEvent", event.clone())?;
        }
        Ok(())
    }

    fn send_event(&mut self, method: &str, event: Value) -> Result<(), OsError> {
        match self.pipe.call(method, event, ANSWER) {
            // The page may leave before it answers.
            Ok(_) | Err(CallError::Refused(_)) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}
