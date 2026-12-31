//! The desktop: windows, themes, and the `os.` messages that control them.
//!
//! Anybody can send these, except where noted. Messages about one window use the message's
//! `window_id`. The others ignore it, and `"desktop"` is the usual value.
//!
//! | Message | Payload | What it does |
//! | :-- | :-- | :-- |
//! | `os.open` | `app` or `arg`, `reuse?`, `message?: { msg_type, payload }` | Opens an app in a new window, or brings one that is open to the front when `reuse` is true, or when the app is about the whole OS, such as Settings. Then sends it `message` |
//! | `os.part` | `arg`: `<window>/<part>:<id of a widget>` | Somebody used a widget in a part of the window that is another app, see [`parts`]. Its message goes to that app. Only the person, see [`Actor::is_owner`] |
//! | `os.view` | `name?` or `arg?` | Opens a second window on the same app, with one of its views. `os.ask_view` is the same, and the renderer opens the agent box too |
//! | `os.new_space` | `name` | Makes a workspace with a folder, and shows it. This and the next two are only for [`Actor::Human`] |
//! | `os.go_space` | `id?` or `arg?` | Shows a workspace, or the person's own desktop |
//! | `os.remove_space` | `id` or `arg` | Closes the windows of a workspace, or leaves one that is on another computer |
//! | `os.put_card` | `app` or `arg` | To the talk of a workspace: opens an app whose card is between the messages |
//! | `os.save_space` | `id` or `arg`, `files?`, `talk?` | Writes a workspace into one file, see [`space_package`] |
//! | `os.open_space` | `package`, `source` | Makes a workspace out of such a file. Only the drawer sends it |
//! | `os.close` | | Closes the window and drops its unanswered questions. Undo opens it again. Agents can only close the apps that they made |
//! | `os.focus` | | Brings the window to the front, also when it was minimized |
//! | `os.minimize` | | Hides the window until the next `os.focus` |
//! | `os.zoom` | | Fills the desktop, or goes back to the old place |
//! | `os.snap` | `side` or `arg`: `left` or `right` | Fills half of the desktop, or goes back to the old place |
//! | `os.move` | `x`, `y` | |
//! | `os.resize` | `w`, `h` | |
//! | `os.theme` | `id` or `arg` | |
//! | `os.setting` | `key` or `arg`, `value` or `checked` | Changes one of [`os_core::Settings`]. `shortcuts.<action>` changes the keys of an action, `null` gives it the usual ones, and `shortcuts` with `{}` resets all. Only [`Actor::Human`] |
//! | `os.scale` | `step` or `arg`: `1`, `-1` or `0` | Makes the whole desktop larger or smaller, or as large as suits the screen. Only [`Actor::Human`] |
//! | `os.secret` | `name` or `arg`, `value` | Keeps a key for the agent or for an outside service, or forgets it when it is empty. Never stored with the event. Only [`Actor::Human`] |
//! | `os.sign_in` | `service` or `arg` | Lets the person sign in at an outside service in their web browser, or tries its key again. Only [`Actor::Human`] |
//! | `os.add_server` | `config`, `connect?` | Adds a server for the agent and for apps, see [`os_core::Servers`]. What the person pastes comes as the key `server.new` instead. With `connect` it is reached at once, but a program never starts by that. This and the next two are only for [`Actor::Human`] |
//! | `os.remove_server` | `service` or `arg` | Takes a server away with all its keys. Undo brings it back without them |
//! | `os.copy_sign_in` | `service` or `arg` | Puts the address of the page where the person signs in now on the clipboard, for when no web browser opened |
//! | `os.find_servers` | `words` | Looks in the public list of servers. Without words it only reads again which ones the person has |
//! | `os.undo`, `os.redo` | | One step in the history. Only a person, here or remote |
//! | `os.travel` | `position` or `arg` | The moment after that many changes. Only a person, here or remote |
//! | `os.undo_run` | `arg`: id of the run, or `conversation`: its id | Takes back what an agent and its helpers changed for one request, or all that the conversation changed since YOLO began. What others did later stays. Only a person, here or remote |
//! | `os.permit`, `os.deny` | `arg`: id of the question, `always?` | Only the person, here or at another computer of their own |
//! | `os.share` | `role` or `arg`: `viewer` or `editor` | Invites others to the window, or to everything with the window id `desktop`. The link is in [`os_core::SystemInfo::invites`]. Only [`Actor::Human`] |
//! | `os.unshare` | `id?` or `arg?` | Ends an invitation, or all that there are to the window. Whoever came with it has to go. Only [`Actor::Human`] |
//! | `os.offer` | | Opens the dialog to share the window. This and the next two are only for [`Actor::Human`] |
//! | `os.copy_link` | `role?` | Puts the link of an invitation to the window on the clipboard, as soon as there is one |
//! | `os.send_link` | `person`, `role?` | Sends it to a contact instead |
//! | `os.join` | `link`, `title?` | Opens a window that somebody else shares. Without a link, a window from another computer connects again |
//! | `os.add_device`, `os.join_device` | `words` | Shows words for a new device of the person, or uses those that another computer shows. The messages about devices are only for [`Actor::Human`] |
//! | `os.answer_device` | `yes`, `look?`, `apps?`, `files?` | Whether the computer that knows the words belongs to the person, and what goes along to it |
//! | `os.stop_pairing` | | The words are over |
//! | `os.change_device` | `id?`, `name?`, `quiet?` | Another name for a device, or for this computer without `id`. With `quiet` its agent doesn't ask here |
//! | `os.remove_device` | `id` or `arg` | The device can't come any more, and is forgotten |
//! | `os.visit` | `id` or `arg` | Shows the desktop of a device in the place of this one |
//! | `os.take_from` | `id`, `look?`, `apps?`, `files?` | Brings settings, apps or files from a device. Nothing here is replaced but the settings |
//! | `os.second_screen` | `id` or `arg`, `on?` | A device shows windows of this desktop. Only the person, here or at another computer of their own. The same goes for the next two |
//! | `os.end_screen` | `id` or `arg` | Its windows come back |
//! | `os.to_screen` | `id` or `arg` | Moves the window to a second screen, or back when it is empty |
//! | `os.save_settings` | | Writes the settings and the saved apps to a file in the workspace. Never a key. Only [`Actor::Human`], as the next one |
//! | `os.use_settings` | `path` or `arg` | Uses such a file |
//! | `os.suggest` | `selected?` | Asks a model what the person could do next in the window, or with the text that they selected in it. It is not stored. This and `os.accept_idea` are only for the person, see [`Actor::is_owner`] |
//! | `os.accept_idea` | `index` or `arg` | Does what one of the ideas says |
//! | `os.ask` | `prompt` or `value`, `target?`, `files?`, `copies?`, `go_on?` | Asks the agent something about the window. `files` are paths in the workspace that come with it, and only the person can give some. With `go_on` it does the rest of what the person began there by hand, and needs no `prompt`. It is only for the person, see [`Actor::is_owner`]. With `copies` 1 it works on a copy of the files, with 2 or 3 that many agents try it, and with 0 it leaves the copy that waits in this conversation. Only [`Actor::Human`] can choose that |
//! | `os.fix` | | Asks the agent to repair the window's error, and removes the error |
//! | `os.cancel` | `id?` | Stops everything that agents are doing for the window, or the one run with this id and its helpers |
//! | `os.end_caller` | `id` or `arg` | An agent outside of SalmOS loses the windows that it got, see [`os_core::Caller`]. Only the person, see [`Actor::is_owner`] |
//! | `os.pause_agent`, `os.resume_agent` | `id?` or `arg?` | All agents keep their requests, but start nothing until they may go on. With the id of a run only this one and its helpers. Only a person, here or remote |
//! | `os.stop` | `id?` | Stops the shell commands that the window runs, or the one with this number. Only a person, here or remote |
//! | `os.type` | `text`, `paste` or `key`, and `cols`, `rows` | Types into the program that runs in the window's terminal. It is not stored. Only [`Actor::Human`] |
//! | `os.learn_word` | `word`, `forget?` | From now on, this word is spelled right in every document, or not any more. Only the person here |
//! | `os.copy_lines` | `id` of a widget, `selection` | Copies lines of a long document that the screen doesn't have. Only the person here |
//! | `os.hand_over` | `rows`: [`os_core::GivenRow`]s, `from?`, or `text` with `from?`, `widget?`, `column?` | The person let go of rows of the window `from` here, or pasted a text that has some, see [`os_core::handing`]. It is not stored. Only the person, see [`Actor::is_owner`] |
//! | `os.edit` | `id` of a widget, `version`, `steps`, `selection?`, `put?` | What somebody typed in a document. It goes through the gate as a command of the window. Only a person, here or remote |
//! | `os.fill` | `id` of a widget, `at`, `from?`, `copy?`, `instead_of?` | Fills cells of a table like the examples in `from`, or like the others in their column. Formulas and numbers count on, and for the rest the agent gets one quick question. With `copy` it only copies, and `instead_of` is a run to take back first. Only a person, here or remote. A remote one never asks the agent |
//! | `os.look` | `id` of a widget, `first`, `count`, `selection` | Which lines of a document somebody needs, and what they have selected. It is not stored. Only a person, here or remote |
//! | `os.touch` | `touch`, an [`os_core::page::Touch`] | A click, a turn of the wheel or a key on the picture of a web page. It is not stored. Only [`Actor::Human`] |
//! | `os.clear_chat` | | Empties the conversation of the window, or that of the desktop, and the agent forgets it. Only a person, here or remote |
//! | `os.wait_for` | `run`, `when` | The agent ends this run and goes on when something happens, see [`crate::runtime::matters`]. Only its tool `wait_for` sends it, and the person is asked |
//! | `os.matter` | `id`, `do` or `arg`: `show`, `pause`, `resume` or `stop` | Decides about such a work. This and the next one only the person, see [`Actor::is_owner`] |
//! | `os.answer_matter` | `id`, `value` | Tells the agent something about it |
//! | `os.schedule` | `prompt`, `repeat`, `time`, `day?`, `id?` | Gives the agent a task for a certain time, or changes one. The fields are those of [`os_core::Plan`] |
//! | `os.schedule_switch` | `id` or `arg`, `checked` | Turns a task on or off |
//! | `os.unschedule`, `os.run_scheduled` | `id` or `arg` | Deletes a task, or starts it now |
//! | `os.dismiss_error` | | Removes the error |
//! | `os.dismiss_notice` | | Removes what the app of the window told the person. Only the person, see [`Actor::is_owner`] |
//! | `os.save_app` | | Keeps the window's app in the drawer, if an agent made it. The messages about the drawer are only for [`Actor::Human`] |
//! | `os.keep_changes` | `run?` | From now on, the installed app of the window opens with what agents changed in it. With the id of a run, these are all the apps that it changed |
//! | `os.show_changes` | | Each screen outlines what an agent changed in the app of the window, for a moment |
//! | `os.put_back` | `id` or `arg`: that of a mark | Puts back a single thing that an agent did in the window, see [`os_core::AgentMark`]. This and the next one are only for the person, see [`Actor::is_owner`] |
//! | `os.is_right` | `id?` or `arg?` | The person has looked at a mark, or at all in the window, and it goes away |
//! | `os.remark` | an [`os_core::Remark`] | An agent says something about a place in the window: a note, or a doubt. It is not stored. Nobody else hears it |
//! | `os.remove_changes` | | The installed app of the window is the original again, here and whenever it opens |
//! | `os.import_app` | `package`, `source` | Keeps an app that the person has looked at in the drawer |
//! | `os.tag_app` | `app`, `tags` | Gives a saved app these tags, separated by commas |
//! | `os.limit_app` | `app`, `may`: a list of words | Lets a saved app do only this, and never more than it asks for. With `ask_again`, the id of a service, it has to ask again before it reads there |
//! | `os.look_for_updates` | | Finds out which saved apps have a new version. SalmOS does it once a day too |
//! | `os.update_app` | `app`, `package`, `source` | Puts the version that the person has looked at in the place of a saved app |
//! | `os.skip_update` | `app`, `version` | Doesn't offer this version any more. A skill has `skill:` before its name |
//! | `os.try_app` | `package`, `source` | Opens an app that the drawer doesn't have, with practice files |
//! | `os.review_app` | `app`, or `package` and `source` | The person's agent reads the code of an app and says what it found, see [`os_core::Review`]. Only the person, see [`Actor::is_owner`] |
//! | `os.add_skill` | `package`, `source`, `replace?` | Keeps a skill that the person has looked at, or puts its new version in the place of the old one. See [`crate::skills`] |
//! | `os.write_skill` | `text`, `skill?` | Changes the text of a skill, or makes a new one |
//! | `os.switch_skill` | `skill`, `checked` | Whether the agent sees a skill |
//! | `os.trust_skill` | `skill`, `checked` | Whether the files of somebody else's skill, as they are now, count like the person's own words. Only the person, see [`Actor::is_owner`] |
//! | `os.remove_skill` | `skill` | Takes a skill away |
//! | `os.export_skill` | `skill` | Writes a skill to `skills/` in the workspace |
//! | `os.export_app` | `app`, `with_data`, `as_folder` | Writes a saved app to `apps/` in the workspace |
//! | `os.remove_app` | `app` | Takes an app out of the drawer |
//! | `os.import_theme` | `source` | Adds a theme that the person has looked at, and uses it. Only [`Actor::Human`] |
//! | `os.pin` | `arg`: id of an icon, `at?` | Puts an icon on the desktop, or moves it to this place. The id is `os.open:<app>` or `os.open_path:<path>`. The three messages about icons are only for [`Actor::Human`] |
//! | `os.unpin` | `arg`: id of an icon | Takes an icon away. The app or file stays |
//! | `os.reset_icons` | | Puts back the apps of SalmOS that were taken away |
//! | `os.open_path` | `path` or `arg`, `line?` | Opens a file or folder in the app for it. Only a person, here or remote |
//! | `os.copy_files` | `paths`, `cut?` | What to paste next in Files. Not for the agent itself |
//! | `os.remove_theme` | `id` or `arg` | Removes a theme that was added. Only [`Actor::Human`] |
//! | `os.build` | `goal` or `value`, `name?`, `app?`, `run?` | An agent makes a whole app in the background, or a new version of a saved one. With the id of a finished run, the app does the same as that run, and `goal` only says what is different each time. That is only for [`Actor::Human`] |
//! | `os.change_build` | `build`, `prompt` | The agent goes on with a build that nobody works on. `os.ask` and `os.fix` of a trial window do the same |
//! | `os.try_build` | `build` | Opens an app that is not installed in a window of its own, with practice data. The messages about builds are only for [`Actor::Human`], but remote people can send `os.build` |
//! | `os.install_build` | `build`, `version` | Puts this version of a finished build in the drawer |
//! | `os.remove_build` | `build` | Deletes a build. Undo doesn't bring it back |
//! | `os.keep_branch` | `branch`, `leave?`, `replace?`: lists of paths | Puts what an agent did in a copy into the person's files, but for `leave`. Files that the person changed too have to be in one of the lists. The three messages about copies are only for the person, see [`Actor::is_owner`] |
//! | `os.discard_branch`, `os.reopen_branch` | `branch` | Decides against a copy, or takes that back for some days |
//! | `os.introduce` | `handle`, `name?`, `about?` | Puts the person's card on the server, so that others find them. The messages about people are only for the person, here or at another computer of their own. `person` is the key of a card |
//! | `os.delete_card` | | Takes the person's card from the server, with the letters that wait for them there. Undo doesn't bring it back |
//! | `os.find_person` | `value`, `typing?` | Looks on the server for people with these words in their name, handle or account on GitHub. The answer is in [`os_core::Circle::lookup`]. With `typing` it waits a moment for more letters |
//! | `os.github` | `step` or `arg`: `begin`, `look`, `cancel` or `forget` | The person shows which account on GitHub is theirs, or takes that back. See [`os_core::Circle::sign_in`] |
//! | `os.add_person`, `os.refuse_person` | `person` or `arg` | Adds somebody who was found or who asked, or says no. For a contact who has not said yes it asks again |
//! | `os.change_person` | `person`, `answers?`: an [`os_core::AnswerRule`], `folders?` | What their agent hears from this one, and from which folders |
//! | `os.remove_person` | `person` or `arg` | Forgets a contact, and what they and the person said |
//! | `os.read_person` | `person` or `arg` | The person has seen what is new from them |
//! | `os.send_app` | `app`, `person`, `with_data` | Sends a saved app to a contact, with what it remembers if they say so |
//! | `os.look_at_gift` | `talk` | Shows an app that a contact sent in the drawer, where the person can get it |
//! | `os.say` | `person`, `value` | Writes to somebody. Here `person` can also be `@handle` |
//! | `os.ask_person` | `person`, `value` | Asks their agent, or those of a whole group |
//! | `os.answer_person`, `os.refuse_answer` | `talk` or `arg`, `value` | Answers a question of somebody's agent, or gives no answer |
//! | `os.group`, `os.change_group` | `name` or `group`: its handle, `people?`: keys, `folders?` | Makes a group, or changes it |
//! | `os.remove_group` | `group` or `arg` | Forgets a group. Its people stay contacts |
//!
//! Apps send them with `Command::Send` and need `Capability::Desktop`, and so do apps that
//! have a widget with an `os.` id. `os.ask`, `os.build`, `os.fix` and `os.cancel` are not for agents. The four
//! messages about tasks come from the person at this computer, and all others have to ask.

mod arranging;
mod asking;
mod cards;
mod changed;
mod differing;
mod icons;
mod notices;
mod outlined;
mod parts;
mod room;
mod screen;
mod session;
mod signs;
mod space_package;
mod spaces;
mod stand_in;
mod themes;
mod title_menu;
mod views;
mod windows;

pub use os_core::Rect;
use os_core::{ASK_VIEW, Actor, App, Message, OsError, to_translate};
use serde_json::Value;

use crate::apps::{SETTINGS_ID, needs_one_window};
use crate::drawer::memory::recall;
use crate::effects::files_changed;
use crate::history::Author;
use crate::origin::carried;
use crate::permissions::{changes_people, changes_servers, may_send};
use crate::runtime::devices::changes_devices;
use crate::runtime::matters::decides_about_matters;
use crate::runtime::schedule::changes_schedule;
use crate::runtime::{Cause, Runtime};

pub(crate) use changed::KeptChanges;
pub(crate) use outlined::Shown;
pub(crate) use parts::SHOWN;
pub(crate) use screen::{check_bar, check_view};
pub(crate) use space_package::{PackedSpace, count_files, may_of_all, programs_in};
pub(crate) use spaces::{folder_of, memory_in};
pub(crate) use windows::{Window, Windows, first_size, is_reserved, was_patched};

/// The registry id of the app that draws the taskbar, and the `window_id` for its messages.
pub const BAR_ID: &str = "os_bar";
/// The `window_id` for messages about the whole desktop.
pub const DESKTOP_ID: &str = "desktop";

const FIX_PROMPT: &str = to_translate("Fix the error of this window");

const DEFAULT_THEME: &str = "upstream";

impl Runtime {
    /// Tells the OS which part of the screen is for windows, in logical pixels: all of it but the
    /// taskbar.
    pub fn set_area(&mut self, area: Rect) {
        if self.windows.area() != area {
            self.windows.set_area(area);
            self.version += 1;
        }
    }

    /// The id of the theme.
    pub fn theme(&self) -> &str {
        &self.theme
    }

    /// Shows an error with a `[Fix]` button. Nothing happens when the window is gone. The
    /// taskbar has no place for one, so the front window shows it.
    pub fn set_error(&mut self, window_id: &str, error: Option<String>) {
        if let (BAR_ID, Some(error)) = (window_id, &error) {
            return self.show_error(window_id, error.clone());
        }
        self.change_window(window_id, |window| window.error = error);
    }

    /// Shows an error on the front window when its own window is gone. An empty desktop has no
    /// place for words, so Settings opens to say it.
    pub(crate) fn show_error(&mut self, window_id: &str, error: String) {
        if self.windows.front().is_none()
            && let Ok(settings) = self.registry.open(SETTINGS_ID)
        {
            self.open_window(SETTINGS_ID, settings, None);
        }
        let front = self.windows.front().map(|window| window.id.clone()).unwrap_or_default();
        let is_open = self.windows.get(window_id).is_some();
        self.set_error(if is_open { window_id } else { &front }, Some(error));
    }

    fn change_window(&mut self, window_id: &str, change: impl FnOnce(&mut Window)) {
        if let Some(window) = self.windows.get_mut(window_id) {
            change(window);
            self.version += 1;
        }
    }

    /// `run` is what an agent sends it for.
    pub(crate) fn handle_os_message(
        &mut self,
        message: &Message,
        run: Option<String>,
    ) -> Result<(), OsError> {
        if !may_send(&message.actor, &message.msg_type) {
            let (actor, msg_type) = (&message.actor, &message.msg_type);
            return Err(OsError::Denied(format!("{actor} can't send `{msg_type}`")));
        }
        let by = Author { actor: message.actor.clone(), run };
        if matches!(by.actor, Actor::Agent(_)) && arranging::arranges(&message.msg_type) {
            return self.arrange(message, &by);
        }
        self.carry_out(message, &by)
    }

    /// Carries out an `os.` message that passed [`may_send`]: one line for each, see the table at the top.
    fn carry_out(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let id = &message.window_id;
        match message.msg_type.as_str() {
            "os.open" => self.open(message, by)?,
            "os.view" | ASK_VIEW => self.open_view(message)?,
            "os.put_card" => self.put_card(message, by)?,
            "os.new_space" => self.new_space(message)?,
            "os.save_space" => self.save_space(message)?,
            "os.open_space" => self.open_space(message)?,
            "os.go_space" => self.go_space(message)?,
            "os.remove_space" => self.remove_space(message, by)?,
            "os.close" => self.close(id, by)?,
            "os.focus" if self.works_alone(by) => {}
            "os.focus" => self.focus(id)?,
            "os.edit" | "os.look" | "os.fill" if self.pass_to_host(message) => {}
            "os.edit" => self.type_in_document(message)?,
            "os.fill" => self.fill_cells(message)?,
            "os.copy_lines" => self.copy_lines(message)?,
            "os.learn_word" => self.learn_word(message)?,
            "os.look" => self.look_at_document(message)?,
            "os.minimize" => self.windows.find_mut(id)?.place.minimized = true,
            "os.zoom" => self.windows.zoom(id)?,
            "os.snap" => self.snap(message)?,
            "os.move" => {
                self.windows.move_to(id, number(message, "x")?, number(message, "y")?)?;
            }
            "os.resize" => {
                self.windows.resize(id, number(message, "w")?, number(message, "h")?)?;
            }
            "os.theme" => self.use_theme(text(message, "id")?)?,
            "os.save_app" => self.save_app(message)?,
            "os.keep_changes" => self.keep_changes(message, by)?,
            "os.show_changes" => self.show_changes(id)?,
            "os.put_back" => self.put_back(message, by)?,
            "os.remark" => self.take_remark(message, by)?,
            "os.is_right" => self.accept_marks(message)?,
            "os.remove_changes" => self.remove_changes(id, by)?,
            "os.import_app" => self.import_app(message)?,
            "os.try_app" => self.try_app(message)?,
            "os.review_app" => self.review_app(message)?,
            "os.tag_app" => self.tag_app(message)?,
            "os.look_for_updates" => self.look_for_updates(),
            "os.update_app" => self.update_app(message)?,
            "os.skip_update" => self.skip_update(message)?,
            "os.limit_app" => self.limit_app(message)?,
            "os.export_app" => self.export_app(message)?,
            "os.send_app" => self.send_app(message)?,
            "os.look_at_gift" => self.look_at_gift(message, by)?,
            "os.remove_app" => self.remove_app(message)?,
            "os.add_skill" => self.add_skill(message)?,
            "os.remove_skill" => self.remove_skill(message)?,
            "os.switch_skill" => self.switch_skill(message)?,
            "os.write_skill" => self.write_skill(message)?,
            "os.trust_skill" => self.trust_skill(message)?,
            "os.export_skill" => self.export_skill(message)?,
            "os.import_theme" => self.import_theme(message)?,
            "os.remove_theme" => self.remove_theme(text(message, "id")?)?,
            "os.pin" | "os.unpin" | "os.reset_icons" => self.change_icons(message)?,
            "os.open_path" => {
                let payload = self.opening(message)?;
                self.open(&Message { payload, ..message.clone() }, by)?;
            }
            "os.copy_files" => self.copy_files(message)?,
            "os.build" => self.request_build(message)?,
            "os.change_build" => self.change_build(message)?,
            "os.try_build" => self.try_build(message)?,
            "os.install_build" => self.install_build(message)?,
            "os.remove_build" => self.remove_build(message)?,
            "os.keep_branch" | "os.discard_branch" | "os.reopen_branch" => {
                self.decide_about_branch(message)?;
            }
            "os.setting" => self.change_setting(message)?,
            "os.scale" => self.step_scale(message)?,
            "os.undo" => self.undo()?,
            "os.redo" => self.redo()?,
            "os.travel" => self.travel_from(message)?,
            "os.permit" | "os.deny" => self.answer(message)?,
            "os.share" => self.invite(message)?,
            "os.unshare" => self.unshare(message)?,
            "os.offer" => self.offer(message)?,
            "os.copy_link" | "os.send_link" => self.hand_out_link(message)?,
            "os.join" => self.join(message)?,
            "os.second_screen" => self.change_screen(message, by)?,
            "os.end_screen" => self.end_screen(text(message, "id")?),
            "os.to_screen" => self.change_screen_of(message)?,
            "os.save_settings" => self.save_settings_file(message)?,
            "os.use_settings" => self.use_settings_file(message)?,
            msg_type if changes_devices(msg_type) => self.change_devices(message)?,
            "os.suggest" => self.suggest(message)?,
            "os.accept_idea" => self.accept_idea(message)?,
            "os.ask" => self.ask(message)?,
            "os.fix" => self.fix(message)?,
            "os.cancel" => match message.text("id") {
                Some(run) => self.stop_runs(|it| it.id == run),
                None => self.stop_runs(|it| it.window_id == *id),
            },
            "os.stop" => match message.text("id") {
                Some(program) => self.stop_program(program)?,
                None => self.stop_programs(id),
            },
            "os.undo_run" => match message.text("conversation") {
                Some(conversation) => self.undo_yolo(conversation, &by.actor)?,
                None => self.undo_run(text(message, "arg")?, &by.actor)?,
            },
            "os.end_caller" => self.end_caller(text(message, "id")?)?,
            "os.mode" => self.change_mode(message)?,
            msg_type if changes_servers(msg_type) => self.change_servers(message)?,
            "os.sign_in" => self.sign_in(text(message, "service")?)?,
            "os.pause_agent" | "os.resume_agent" => self.pause_or_resume(message)?,
            people if changes_people(people) => self.decide_about_people(message)?,
            msg_type if changes_schedule(msg_type) => self.change_schedule(message)?,
            "os.wait_for" => self.agreed_to_wait(text(message, "run")?)?,
            msg_type if decides_about_matters(msg_type) => self.change_matter(message)?,
            "os.clear_chat" => self.forget_conversation(id),
            "os.dismiss_notice" => self.forget_notice(id),
            "os.dismiss_error" => self.windows.find_mut(id)?.error = None,
            other => return Err(OsError::Invalid(format!("the OS has no message `{other}`"))),
        }
        Ok(())
    }

    /// `os.focus`: brings the window to the front, and shows its workspace if it is in another one.
    fn focus(&mut self, id: &str) -> Result<(), OsError> {
        let window = self.windows.find_mut(id)?;
        if window.is_away && window.screen.is_none() {
            self.go_to(self.space_of(id).map(|space| space.id.clone()));
        }
        self.windows.focus(id)?;
        self.forget_notice(id);
        // The page of a window that was minimized goes on.
        self.move_hand(id);
        Ok(())
    }

    /// `os.snap`: fills the left or the right half of the desktop.
    fn snap(&mut self, message: &Message) -> Result<(), OsError> {
        let side = text(message, "side")?;
        let side = serde_json::from_value(side.into())
            .map_err(|_| OsError::Invalid(format!("`{side}` is not a side, only left or right")))?;
        self.windows.snap(&message.window_id, side)
    }

    /// `os.travel`: goes to another moment in the history. The window that sent it stays in front.
    fn travel_from(&mut self, message: &Message) -> Result<(), OsError> {
        let id = &message.window_id;
        let position = message.index("position");
        let position = position.or_else(|| message.text("arg")?.parse().ok());
        let was_front = self.windows.front().is_some_and(|front| front.id == *id);
        let result = self.travel(position.ok_or_else(|| missing("position"))?);
        // A window that comes back must not cover the slider under the person's mouse.
        if was_front && self.windows.get(id).is_some() {
            self.windows.focus(id)?;
        }
        result
    }

    pub(crate) fn open(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let app_id = text(message, "app")?;
        let first_message = match message.payload.get("message") {
            None | Some(Value::Null) => None,
            Some(first) => {
                let msg_type = first["msg_type"].as_str().ok_or_else(|| missing("msg_type"))?;
                if msg_type.starts_with("os.") {
                    return Err(OsError::Denied("the first message must be for the app".into()));
                }
                Some((msg_type.to_string(), first["payload"].clone()))
            }
        };
        let source = self.saved_code(app_id);
        let may_reuse =
            message.payload["reuse"] == true || source.is_none() && needs_one_window(app_id);
        let latest = self.windows.latest_of(app_id, source.as_deref());
        let memory = self.memory_name(app_id);
        let open = self.window_with_memory(&memory).or(latest.filter(|_| may_reuse));
        let window_id = match open {
            Some(id) => {
                if !self.works_alone(by) {
                    self.windows.focus(&id)?;
                }
                id
            }
            None => {
                let (mut app, problem) = match &source {
                    Some(source) => ((self.from_source)(app_id, source)?, None),
                    None => self.open_installed(app_id)?,
                };
                let memory = (!app.remembers().is_empty()).then_some(memory);
                if let Some(memory) = &memory
                    && let Some(data) = self.memory.read(memory)?
                {
                    recall(app.as_mut(), &data)?;
                }
                let was_made_or_changed = source.is_some() || was_patched(app.as_ref());
                let id = self.open_window(app_id, app, source);
                let (screen, is_quiet) = (self.screen_of(&message.actor), self.works_alone(by));
                let window = self.windows.find_mut(&id)?;
                (window.memory, window.screen, window.error) = (memory, screen, problem);
                window.place.minimized = is_quiet;
                if was_made_or_changed {
                    self.mark_opened(app_id, &id);
                }
                id
            }
        };
        if let Some((msg_type, payload)) = first_message {
            self.mark_window(&window_id, &carried(&message.payload));
            let first = Message::new(message.actor.clone(), window_id, msg_type, payload);
            self.enqueue(first, Cause::Action(by.run.clone()));
        }
        Ok(())
    }

    /// Puts an app in a new window and returns the window's id. An app that shows files gets
    /// `files_changed` right away, so that it can load its first folder.
    pub(crate) fn open_window(
        &mut self,
        app_id: &str,
        app: Box<dyn App>,
        source: Option<String>,
    ) -> String {
        let was_used = |id: &str| self.history.knows_window(id);
        let window = self.windows.open(app_id, app, source, was_used);
        let (id, wants_files_changed) = (window.id.clone(), window.wants_files_changed());
        self.put_in_space(&id);
        // An older window may have had this id.
        self.forget_conversation(&id);
        self.forget_opened(&id);
        self.forget_documents(&id);
        if wants_files_changed {
            self.enqueue(files_changed(&id), Cause::PartOf(None));
        }
        self.announce_opened_window(&id);
        id
    }

    /// The files of a window that comes from elsewhere can be others than those that it saw last.
    pub(crate) fn tell_about_files(&mut self, id: &str) {
        if self.windows.get(id).is_some_and(Window::wants_files_changed) {
            self.enqueue(files_changed(id), Cause::PartOf(None));
        }
    }
}

/// A text from the payload. A widget such as `os.theme:win95` carries it as `arg`.
pub(crate) fn text<'a>(message: &'a Message, key: &str) -> Result<&'a str, OsError> {
    message.text(key).or_else(|| message.text("arg")).ok_or_else(|| missing(key))
}

fn number(message: &Message, key: &str) -> Result<i32, OsError> {
    let number = message.payload.get(key).and_then(Value::as_i64);
    number.and_then(|number| i32::try_from(number).ok()).ok_or_else(|| missing(key))
}

pub(crate) fn missing(key: &str) -> OsError {
    OsError::Invalid(format!("the message needs `{key}`"))
}

#[cfg(test)]
mod tests;
