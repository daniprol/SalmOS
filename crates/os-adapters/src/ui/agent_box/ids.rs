//! The ids of the buttons in the agent box, on the window `desktop`, and of the rows with a number.

pub const ASK: &str = "box.ask";
/// Beside the Ask button, while SalmOS covers the whole screen.
pub const LEAVE_FULL_SCREEN: &str = "leave_full_screen";
pub const CLOSE_ANSWER: &str = "box.close";
pub const SHOW_CHANGES: &str = "box.changes";
pub const UNDO: &str = "box.undo";
pub const COPY_CELLS: &str = "box.only_copy";
/// From now on, the app that the agent changed opens like this.
pub const KEEP: &str = "box.keep";
pub const SAVE: &str = "box.save";
pub const RETRY: &str = "box.retry";
pub const STOP: &str = "box.stop";
/// Shows every step in the app Agents: of the answer, or of the work that goes on.
pub const STEPS: &str = "box.steps";
pub const WORK_STEPS: &str = "box.work_steps";
/// Shows an app that the agent made in the background. The person decides there what happens with it.
pub const SEE_BUILD: &str = "box.build";
/// Asks what should be different each time, and then an app does the same as the request.
pub const MAKE_APP: &str = "box.make_app";
/// Opens the page of a service that the agent needs, or the sign-in there. The id of the service comes after a colon.
pub const CONNECT: &str = "box.connect";
pub const SIGN_IN: &str = "box.sign_in";
pub const MAKE_SKILL: &str = "box.make_skill";
/// The chip with that request. A click goes back to the answer.
pub const MAKING: &str = "box.making";
pub const RESUME: &str = "box.resume";
pub const SETUP: &str = "box.setup";
/// What the next request is about. A click drops it, or takes the window back.
pub const WINDOW: &str = "box.window";
pub const WIDGET: &str = "box.widget";
/// The files that go along with the request: one with its number, such as `box.file:0`, or all of them.
pub const FILE: &str = "box.file";
pub const FILES: &str = "box.files";
pub const POINT: &str = "box.point";
/// Shows the conversation about the window, or puts it away.
pub const GROW: &str = "box.grow";
/// Asks for ideas for what to do next.
pub const IDEAS: &str = "box.ideas";
/// One of them, with its number, such as `box.idea:0`.
pub const IDEA: &str = "box.idea";
/// Lets the agent go on with what the person began by hand.
pub const GO_ON: &str = "box.go_on";
/// A result of the search, with its number, such as `box.found:0`. A click opens it.
pub const FOUND: &str = "box.found";
/// The row that asks the agent instead of opening a result.
pub const ASK_ROW: &str = "box.ask_row";
/// The text of the answer, for scrolling.
pub const ANSWER: &str = "box.answer";

/// An id with a number after its prefix, such as `box.found:2` or `box.copy:3`.
pub fn numbered(prefix: &str, number: usize) -> String {
    format!("{prefix}:{number}")
}

/// The number in an id that [`numbered`] made with this prefix. `None` for any other id.
pub fn number_of(prefix: &str, id: &str) -> Option<usize> {
    let number = id.strip_prefix(prefix)?.strip_prefix(':')?;
    number.parse().ok()
}
