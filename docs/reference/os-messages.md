# OS messages

Messages whose name starts with `os.` control the desktop. You send them with the mouse and the keys,
agents with `send_message`, scripts with `send`, and Lua apps with `cmd.send` if they have the capability
`desktop`.

A message about one window goes to that window. For the others, use `desktop` as the window.

## Windows

| Message | Fields | |
| :-- | :-- | :-- |
| `os.open` | `app`, `reuse?`, `message?` | Opens an app in a new window. When `reuse` is true, one that is open comes to the front instead. This always happens for apps about the whole OS, such as Settings and Agents. `message` is `{ msg_type, payload }`, sent to the new app |
| `os.view` | `name?` | Opens [a second window](../apps/rules.md#other-views-of-the-same-data) on the same Lua app, with one of its views. `os.ask_view` does the same, and the agent box opens too |
| `os.close` | | Closes the window. Undo opens it again. Agents can only close the apps that they made |
| `os.focus` | | Brings the window to the front, also when it was minimized |
| `os.minimize` | | Hides the window until the next `os.focus` |
| `os.zoom` | | Fills the desktop, or goes back to the old place |
| `os.snap` | `side` | Fills the `left` or the `right` half of the desktop, or goes back to the old place |
| `os.move` | `x`, `y` | |
| `os.resize` | `w`, `h` | |
| `os.theme` | `id` | Changes the theme of the desktop |

## Icons and copied files

Only the person, here or at [another computer of theirs](../devices.md), can change the icons. In a window whose code an agent changed, SalmOS asks.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.pin` | `arg`, `at?` | Puts an icon on the desktop, or moves it to the position `at`, from 0. `arg` is `os.open:<app>` or `os.open_path:<path>` |
| `os.unpin` | `arg` | Takes the icon away |
| `os.reset_icons` | | Brings the icons of all apps of SalmOS back |
| `os.remark` | `value`, `words`, `beside?`, `is_doubt?`, `source?` | Only from an agent that works on a request. Puts its words beside the text `value` in the window, as a [mark](../agents/marks.md) that only the person sees |
| `os.open_path` | `arg`, `line?` | Opens a file or folder of the workspace in the app that is for it, which gets `open_file` with `path` and `line`, from 1. Agents use `os.open` |
| `os.copy_files` | `paths`, `cut?` | Remembers files for **Paste** in Files. An empty list forgets them. Only the person |

## Documents

What the widget [`Document`](../apps/widgets.md#documentid-path-look) sends. `id` is the widget. Lines and letters count from 0.
In a table, `letter` is the column.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.edit` | `id`, `version`, `steps`, `selection?`, `put?`, `table?` | What somebody typed: steps with `at`, `old` and `new`, for the version that they saw. `put` has a `text` for the place of a `selection` that is longer than what the screen has, and the `look` of the widget. `table` has [changes of a table](../apps/commands.md#documents). Only a person |
| `os.fill` | `id`, `at`, `from?`, `copy?`, `instead_of?` | [Fills cells](../get-started/sheets.md#fill-the-rest-of-a-column) of a table. With `from`, such as `D2:D4`, they go on over `at`, such as `D2:D9`. Without it, the empty cells of the column of `at` are filled like the others. What needs a model is a request to the agent, and with `copy` nothing does. `instead_of` is a run that is taken back first. Only a person, and for a guest it only copies |
| `os.look` | `id`, `first`, `count`, `selection` | Which lines a screen needs, and what is selected. Only a person. It is never stored |
| `os.learn_word` | `word`, `forget?` | From now on, this word is spelled right in every document, or not any more. Only the person, here or at another computer of theirs |
| `os.copy_lines` | `id`, `selection`, `look` | Copies lines that the screen doesn't have. Only the person, here or at another computer of theirs |

## The app drawer

Only the person, here or at [another computer of theirs](../devices.md), can send these. In a window whose code an agent changed, SalmOS asks.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.save_app` | | Keeps the app of the window in the [app drawer](../apps/drawer.md), with all its patches |
| `os.keep_changes` | `run?` | From now on, the installed app of the window opens with the [changes](../apps/patches.md#keep-a-change) that it has now. With `run`, the id of a request to the agent, these are all apps that it changed |
| `os.show_changes` | | Each screen outlines what is different from the original app, for a moment. Guests who use the whole desktop can send it too |
| `os.put_back` | `id` | Takes back one change of an agent, by the id of its [mark](../agents/marks.md) in `Desktop.marks` |
| `os.is_right` | `id?` | Removes a mark, or without `id` all marks of the window |
| `os.remove_changes` | | The installed app of the window is the original again, here and in each new window |
| `os.tag_app` | `app`, `tags` | `tags` is a text with commas, such as `time, kitchen` |
| `os.export_app` | `app`, `with_data?`, `as_folder?` | Writes the app as a [package](../apps/packages.md) to `apps/<app>.salmos` in the workspace. `with_data` puts what it remembers into it. `as_folder` writes the folder `apps/<app>/` for a repository, without data, and can say more about it in `version`, `about`, `news` and `tag` |
| `os.import_app` | `package`, `source` | Keeps the app of a [package](../apps/packages.md). It never gets more abilities than it has at this moment. Another version of an app from the same [address](../apps/packages.md#addresses) takes its place, unless somebody changed its code. `source` says where it is from, such as `{ "from": "link", "address": "a.example/water.lua", "site": "a.example" }` |
| `os.try_app` | `package`, `source` | Opens the app of a package with practice files, without keeping it |
| `os.review_app` | `app`, or `package` and `source` | The agent reads the code of a saved app, or of one that the person looks at, and says [what it found](../apps/drawer.md#a-review-by-your-agent). Not for compiled apps |
| `os.limit_app` | `app`, `may` | Lets the app do only what is in the list `may`, such as `["fs_read", "site:a.example"]`, and never more than it asks for. It can take away a website that the person added, but not add one. With `ask_again`, such as `"github"`, a yes for always to reading at this service is over |
| `os.look_for_updates` | | Finds out which apps have a new version, but not for those from a tag or a commit. SalmOS does it by itself once a day |
| `os.update_app` | `app`, `package`, `source` | Puts this version in the place of the app. It has to come from where the app came from |
| `os.skip_update` | `app`, `version` | Doesn't offer this version again |
| `os.remove_app` | `app` | Takes the app out of the drawer |

`os.open` opens the apps of the drawer too.

## Skills

For the [skills](../agents/skills.md) of the agent. Only the person can send these too.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.add_skill` | `package`, `source`, `replace?` | Keeps a skill that the person looked at. A new version from the same address takes the place of the old one, and with `replace` so does any other skill with this name |
| `os.write_skill` | `skill`, `text` | Puts this text in the place of its `SKILL.md`. It gets no updates from then on |
| `os.switch_skill` | `skill`, `checked` | Whether the agent sees it without being told |
| `os.trust_skill` | `skill`, `checked` | The person has read exactly these files, and they count like their own words. No code of an agent can send it |
| `os.export_skill` | `skill` | Writes its files to `skills/<name>/` in the workspace |
| `os.remove_skill` | `skill` | Removes it. Undo brings it back |

The same goes for the themes that the person [adds](../themes/make-your-own.md#share-a-theme):

| Message | Fields | |
| :-- | :-- | :-- |
| `os.import_theme` | `source` | Adds a theme from its JSON, and uses it |
| `os.remove_theme` | `id` | Removes a theme that was added |

## Builds

A build is an app that the agent makes in the background. Nothing installs itself, so only the person
at this computer can send these, except for `os.build`. No code from an agent can, not even after a question.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.build` | `goal`, `name?`, `app?`, `run?` | An agent makes a whole app in the background. `app` is a saved app that gets a new version. People on other computers can send this too, but not with `run`: that is the id of a finished task of the agent, which the app then does again. `goal` can be empty there, or say what should be different each time |
| `os.change_build` | `build`, `prompt` | The agent goes on with a build that nobody works on |
| `os.try_build` | `build` | Opens the app in a window of its own, with fresh practice data. If it is open already, it comes to the front with the current code |
| `os.install_build` | `build`, `version` | Puts the app in the [app drawer](../apps/drawer.md). `version` is the one that the person saw, and it must still be the current one. Undo takes the app out again |
| `os.remove_build` | `build` | Deletes the build, but not while the agent works on it. An installed app stays. Undo doesn't bring the build back |

While you try an app, it can change only its practice files. It can't run commands, ask the agent, or control
the desktop. A trial is not in the history, and it is over after a restart.

## Work on a copy

An agent can work on a copy of your files. Only the person, here or at [another computer of theirs](../devices.md), can send these three. `branch` is the
id of the copy.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.keep_branch` | `branch`, `leave?`, `replace?` | Puts what the agent changed into your files, as one step that Undo takes back. `leave` lists the paths of files and folders that stay as they are. A file that you changed too, since the copy was made, has to be in `leave` or in `replace` |
| `os.discard_branch` | `branch` | Decides against it |
| `os.reopen_branch` | `branch` | Brings back a copy that was discarded in the last seven days |

## History

| Message | Fields | |
| :-- | :-- | :-- |
| `os.undo`, `os.redo` | | One step. Only a person, here or remote |
| `os.travel` | `position` | The moment after that many changes. Only a person, here or remote |
| `os.undo_run` | `arg`: the id of a request to the agent | Takes back what the agent and its helpers changed for it. What others changed later stays. Only a person, here or remote |
| `os.undo_run` | `conversation`: the id of a conversation, such as `desktop` or `notes` | Does the same for all requests of the conversation since YOLO began |

## Notifications

| Message | Fields | |
| :-- | :-- | :-- |
| `os.dismiss_notice` | | Removes the [notification](../apps/commands.md#notifications) of the window. `os.focus` does it too. Only the person, here or at another computer of theirs |

## Shell commands

| Message | Fields | |
| :-- | :-- | :-- |
| `os.stop` | `id?` | Ends the shell commands that the window runs, or the one with this id. Agents can't send it |
| `os.hand_over` | `rows`, `from?`, or `text` with `from?`, `widget?`, `column?` | The person let go of rows of the window `from` over this one, or pasted a text that has some. Each row is a `line` and `values` by name. Only the person can send it. See [from one app to another](../get-started/files.md#from-one-app-to-another) |
| `os.type` | `text`, `paste` or `key`, and `cols`, `rows` | Types into the program that runs in the window. A key is a name such as `enter`, `up` or `ctrl+c`. `cols` and `rows` are the size of the terminal. Only the person, here or at another computer of theirs. It is never stored, because it can be a password |
| `os.touch` | `touch` | A click, a turn of the wheel or a key on the picture of a web page. Only the person, here or at another computer of theirs. It is never stored either |

## The agent

| Message | Fields | |
| :-- | :-- | :-- |
| `os.ask` | `prompt`, `target?`, `files?`, `copies?`, `with?`, `go_on?` | Asks the agent. `target` is the id of a widget. `files` are paths in the workspace that go along with the question, and only the person can give some. With `go_on`, it does the [rest of what the person began](../agents/overview.md#go-on-with-the-rest) in this window, and needs no `prompt`. With `copies` 1 the agent works on a copy of your files, with 2 or 3 as many agents try it, each on a copy, and with 0 it works on your files although a copy waits in this conversation. `with` is the id of [an agent of others](../agents/other-agents.md), such as `codex`, that does it on a copy. Only the person, here or at [another computer of theirs](../devices.md), can choose these two. Neither an agent nor its code can send this |
| `os.end_caller` | `id` or `arg` | Takes the windows away from [an agent outside of SalmOS](../agents/from-outside.md). Only the person |
| `os.cancel` | `id?` | Stops everything that agents are doing for the window, or the one run with this id and its helpers |
| `os.pause_agent`, `os.resume_agent` | `id?` or `arg?` | All agents keep their requests, but start nothing until they may go on. With the id of a run only this one and its helpers. Only a person, here or remote |
| `os.mode` | `id`, `mode`, `understood?` | Sets the mode `ask`, `auto` or `yolo` of a conversation, or of the one run with this id. `yolo` needs `understood`, which says that the person read the warning. Only the person at this computer. See [Ask, Auto and YOLO](../agents/modes.md) |
| `os.clear_chat` | | Empties the conversation of the window, or that of the desktop, and the agent forgets it. Only a person, here or remote |
| `os.fix` | | Asks the agent to repair the error of the window |
| `os.dismiss_error` | | Removes the error |
| `os.suggest` | `selected?` | Asks a model for up to three [ideas](../agents/overview.md#suggestions) for the window, or for the text in `selected`. Only the person, here or at another computer of theirs. It is never stored, because it can have a private text in it |
| `os.accept_idea` | `index` or `arg` | Does one of these ideas, as the agent would. The first is 0. Only the person, here or at another computer of theirs |

## Work that takes weeks

| Message | Fields | |
| :-- | :-- | :-- |
| `os.matter` | `id`, `do` or `arg` | Decides about [a work](../agents/long-work.md): `show` its window, `pause`, `resume` or `stop` |
| `os.answer_matter` | `id`, `value` | Says something about it to the agent |

Only the person sends these, here or at another computer of their own. `os.wait_for` belongs to the agent's tool `wait_for`, and nobody else can send it.

## Scheduled tasks

| Message | Fields | |
| :-- | :-- | :-- |
| `os.schedule` | `prompt`, `repeat`, `time`, `day?`, `id?` | Gives the agent a task for later. `repeat` is `once`, `hourly`, `daily`, `weekdays` or `weekly`, `time` is such as `08:30`, and `day` such as `monday`. With the `id` of a task it changes that one |
| `os.schedule_switch` | `id`, `checked` | Turns a task on or off |
| `os.unschedule` | `id` | Deletes a task |
| `os.run_scheduled` | `id` | Starts a task now |

The person at this computer sends these at once. For everybody else it is a permission question, and a
timer can't send them.

## People

| Message | Fields | |
| :-- | :-- | :-- |
| `os.introduce` | `handle`, `name?`, `about?` | Puts your card on the server, or changes it |
| `os.delete_card` | | Deletes your card on the server, and what waits there for you |
| `os.find_person` | `value` | Looks for a handle, such as `@marta` |
| `os.add_person` | `person` | Adds whoever was found or waits, or asks them again |
| `os.refuse_person`, `os.remove_person` | `person` | Says no to somebody who waits, or forgets a contact. They hear nothing of it |
| `os.change_person` | `person`, `answers?`, `folders?` | What happens when their agent asks yours: `never`, `ask_me` or `by_itself`, and what it may read then |
| `os.read_person` | `person` | What they sent is not new anymore |
| `os.say` | `person`, `value` | Writes to them |
| `os.send_app` | `app`, `person`, `with_data?` | Sends them an app from the [drawer](../apps/drawer.md#share-an-app). `with_data` puts what it remembers into it |
| `os.look_at_gift` | `talk` | Shows an app that they sent in the drawer, before the person gets it |
| `os.ask_person` | `person`, `value` | Asks their agent, or those of a group |
| `os.answer_person`, `os.refuse_answer` | `talk`, `value` | Answers a question yourself, or not at all |
| `os.group`, `os.change_group`, `os.remove_group` | `name` or `group`, `people?`, `folders?` | Several people whose agents you ask at once |

`person` is the key of a contact, or for `os.ask_person` also the handle of a group. Only the person can send these, here
or at another computer of their own. No agent can, not even after a question: it has the tool
[`ask_people`](../agents/tools.md) instead.

## Your other computers

See [Use your other computers](../devices.md). `id` is the id of a device. Only the person at this computer can send the messages of the first
table, and no code from an agent can, not even after a question.

| Message | Fields | |
| :-- | :-- | :-- |
| `os.add_device`, `os.stop_pairing` | | Shows three words for a new device, or stops that |
| `os.join_device` | `words` | The words of another computer, and its address if it is in another network: `river otter 42 at 100.64.0.5` |
| `os.answer_device` | `yes`, `look?`, `apps?`, `files?` | Whether the computer that knows the words is theirs, and what goes along to it |
| `os.change_device` | `id?`, `name?`, `quiet?` | Another name, or no questions of its agent here. Without an `id` it is about this computer |
| `os.remove_device` | `id` | It can't come in any more |
| `os.visit` | `id` | Shows its desktop on this screen. An empty `id` in a button, `os.visit:`, comes back |
| `os.take_from` | `id`, `look?`, `apps?`, `files?` | Brings settings, apps and files here |
| `os.save_settings`, `os.use_settings` | `path?` | The same through the file `settings.salmos` in the workspace |

The person can also send these from another device:

| Message | Fields | |
| :-- | :-- | :-- |
| `os.second_screen` | `id`, `on?` | Uses a device as second screen, or no longer when `on` is false |
| `os.end_screen` | `arg`: the id | The same as `on` false |
| `os.to_screen` | `arg`: the id | Moves the window to that screen, or back to this computer when it is empty |

## Only for a person

| Message | Fields | |
| :-- | :-- | :-- |
| `os.permit`, `os.deny` | `arg`: the id of the question, `always?`, `trust?` | Answers the permission question. `always` and `trust` are for its other buttons, such as **Allow for this request** and **Allow, and trust a.example here**. Only the person, here or at another computer of their own |
| `os.share` | `arg`: `viewer` or `editor` | Invites others to this window, or to everything with the window id `desktop`. Only the person at this computer |
| `os.unshare` | `arg?`: the id of the invitation | Ends an invitation at once, or without an id all that there are to this window. Only the person at this computer |
| `os.offer` | | Opens the dialog **Share…** for this window. Only the person at this computer |
| `os.copy_link` | `role?` | Copies the link of an invitation to this window. Only the person at this computer |
| `os.send_link` | `person`, `role?` | Sends the link of an invitation to this window to a contact. Only the person at this computer |
| `os.join` | `link`, `title?` | Opens a window or a workspace that somebody else shares. Sent without a link to such a window, it connects again. Only the person at this computer |
| `os.new_space` | `name` | Makes [a workspace](../sharing.md#share-a-workspace) with a folder, and goes there. Only the person, here or at another computer of theirs |
| `os.go_space` | `id?` | Shows a workspace, or the person's own desktop. Only the person, here or at another computer of theirs |
| `os.remove_space` | `id` | Closes the windows of a workspace and ends its links, or leaves one on another computer. Only the person, here or at another computer of theirs |
| `os.save_space` | `id`, `files?`, `talk?` | Writes [a workspace into one file](../sharing.md#a-workspace-as-one-file). `files` and `talk` say what goes along. Only the person |
| `os.open_space` | `package`, `source` | Makes a workspace out of such a file. Only the App drawer sends it |
| `os.put_card` | `app` | To the window Talk of a workspace: opens an app that has [a card](../apps/rules.md#a-card-in-a-talk), and shows the card between the messages |
| `os.setting` | `key`, `value` or `checked` | Changes a setting, such as `clipboard`. `language` is `en`, `es`, `fr`, `it`, `de`, `pt` or `gl`, or null for the language of the computer. Only the person at this computer. `about_you` is [the page about them](../agents/about-you.md), at most 4,000 letters. `tools` says which tools of services are on, and `tools_that_read` which ones of an added server run without a question. An agent can propose a [keyboard shortcut](#keyboard-shortcuts), and then SalmOS asks |
| `os.scale` | `step` or `arg`: `1`, `-1` or `0` | Makes the whole desktop larger or smaller, or as large as suits the screen. Only the person at this computer |
| `os.sign_in` | `service` | Opens the page of a [service](../get-started/connections.md) in your web browser, or tries its key again. For a program that the person added it is the yes to start it. Only the person at this computer |
| `os.add_server` | `config`, `connect?` | Adds [a connection](../get-started/connections.md): `config` is an address, a command or JSON. `connect` also reaches it, but never starts a program. Only the person at this computer |
| `os.remove_server` | `service` | Takes an added connection away, with its keys. Undo brings it back without them. Only the person at this computer |
| `os.copy_sign_in` | `service` | Copies the address of the page where you sign in now, for when no web browser opened. Only the person at this computer |
| `os.find_servers` | `words` | Looks in the public list of MCP servers. Without words it reads the own ones again. Only the person at this computer |
| `os.secret` | `name`, `value` | Keeps a key for the agent or for a service, or forgets it when `value` is empty. Only the person at this computer. The key is never stored with the event |

No app can send `os.permit`, `os.deny`, `os.type`, `os.touch`, `os.edit`, `os.fill`, `os.look`, `os.copy_lines`, `os.learn_word`, `os.suggest` or `os.accept_idea`, or show a button that does. Code from an
agent has to ask before it changes a setting, and can never ask for a key. Guests on another computer can't send them
either.

## In a widget

A widget can have such an id if its app has the capability `desktop`. The part after the colon is the
main field: `os.open:notes`, `os.theme:win95`. In code from an agent, `os.undo`, `os.redo` and `os.travel`
are not possible as a widget. Return `cmd.send` instead, and SalmOS asks the person.

## Keyboard shortcuts

They are settings, so `os.setting` changes them:

| `key` | `value` | |
| :-- | :-- | :-- |
| `shortcuts.<action>` | Such as `alt+n`, or several with spaces between them | Gives the action these keys. An empty text takes them away, and `null` brings the usual ones back |
| `shortcuts` | `{}` | Brings all the usual keys back and removes your own shortcuts |

The actions are:

- those of SalmOS, such as `ask`, `switch` or `full_screen`. The state of the desktop, which `inspect_ui` reads,
  lists them with their keys.
- `open:<app>` opens an app, or brings it to the front.
- `ask:<request>` gives the agent this request, as if you had typed it. Only the person at this computer can make
  or change these, because later nobody could tell an agent's words from yours.

Two actions can't have the same keys.

## Scale and sizes

They are settings too, only for the person at this computer. All of them are percents:

| `key` | `value` | |
| :-- | :-- | :-- |
| `scale` | From 100 to 800, or `null` for what suits the screen | How large the whole desktop is |
| `sizes.<part>` | From 75 to 200 | How large `text`, `code`, `icons`, `desktop_icons`, `controls`, `spacing` or `taskbar` is |
| `sizes` | Such as `{ "text": 125, "icons": 125 }` | Several at once. The parts that are not named have the usual size again |

The state of the desktop, which `inspect_ui` reads, has `scale` and `sizes`.
