# Inside: permissions and safety

*For people who read or change the code. [Permissions and safety](../how-it-works/permissions.md) has the rules as a person sees them.*

## The gate

<div class="diagram">
--8<-- "docs/diagrams/gate.svg"
</div>

`check` in `os-engine/src/permissions.rs` decides about every command. It is a pure function: it gets an `Attempt`, which has everything that counts, and
answers `Allow`, `Ask` or `Deny`. It looks nothing up, so every rule can be read and tested in one place. Who may send an
`os.` message with their own hands, and which of them only the person decides about, is in `permissions/messages.rs`.

1. The tools of [services](outside.md#services), the [chat](outside.md#chat) and the [agents of other people](together.md#people-and-letters) have rules of
   their own, which are the same in every mode. A server that the person [added](outside.md#added-servers) has no other ones.
2. `usual` has the rules of the mode Ask. It refuses what the app has no capability for, what is outside of its folders and websites, and what only a
   person can do. A new website of an app that takes some asks everybody, in every mode.
3. What the person does in an app with its original code ends here.
4. An app whose folders and websites the person accepted may use them.
5. What an agent does on a copy, and what certainly stays there, is allowed. A private file isn't.
6. `must_ask` has what asks in every mode: private files, anything that sends or changes after reading foreign words, and hidden files
   except in YOLO.
7. The mode can allow some of the rest, but only for the agent itself.

**Never weaken this file to make something work.** When a feature needs an exception, the feature is probably wrong.

A question is shown by the OS (`question.rs`). It says in one sentence who wants what, and which foreign source the agent has read.

## Whose wish is it

- **Permissions follow the cause.** A command has the actor of the message that caused it. An app can do only what its capabilities list, and a Lua
  patch can't add to that list.
- **Code of an agent acts as an agent.** Whatever makes patched or agent-written code run, a click, a timer or a result, its commands come from
  `agent:<window>`.
- **Results have no rights of their own.** They come from `system`. What an original app does next still counts for the person who began it.
- **Another computer of the person is not this one.** `Actor::Device` answers questions and uses the history, but only `Actor::Human`, who sits here,
  changes settings, modes and keys, and shares. `Actor::is_owner` is both, and that is "the person" on these pages.
- **An actor that nobody knows is a guest.** A new kind of actor starts with the fewest rights.
- **An idea that the person chose acts as `agent:hint`**, because they saw only a few words of it. Nobody else can ask for ideas or choose one.

## Asking

- **Agents ask first.** Deleting files and shell commands ask, unless a person did it in an app whose code was not patched. All that sends
  something to a website asks in the same way: an address, a form, a function of the site.
- **What a person deletes goes to the bin**, and only emptying that asks them too.
- **Only the person can answer.** Guests see the question without its id and buttons.
- **A no ends it.** After it, the window can't ask again until the person uses it.
- **Files that belong together are one question** and one step in the history, with a command each.
- **The page about the person isn't even a question.** Whatever stands in `Settings.about_you` speaks to every later request as the person, so only
  their own hands write it. A file with settings can't bring one either.
- **What the person must know about a window is a sign.** `Desktop.signs` has a strip for it below the title, such as who else uses the window. The
  OS draws it and not the app, so that no app can leave it out or fake it.
- **A shared theme can't hide a question.** `ui/shared_themes.rs` refuses one whose texts or buttons could disappear.

## Foreign words

`origin.rs` remembers where content came from, as an `os_core::Source` (`os-core/src/foreign.rs`). A web page, a letter, the answer of a service, the output of `curl` and the words of a guest are
foreign. A mark goes along with the content: from a page to the agent that read it, to the file that it writes, to the next agent that reads this
file. The marks last over a restart.

- **A web page is data.** The Browser app gets it as an `os_core::Page`. Its words are only ever the text of a widget, never an id, a message or an
  error. The same goes for letters and chats.
- **A skill from somebody else is foreign too**, until the person says that they have read exactly these files ([why](agents.md#skills)).
- **Nobody looks for bad sentences.** Where something came from is known, what it wants isn't.
- **What the person has in their folder without a mark counts as theirs.** This is the weak place of the idea, and
  [the page for people](../agents/modes.md#the-limits-honestly) says so.

## Files from outside

A person drops files on a window or pastes them, and an app gets them. `os-engine/src/taking.rs` is the only way in.

- **Only the screen can start it.** `Runtime::take_in` is a function and not a message. A message with a path outside of the workspace would let an
  agent or a guest read every file of the person.
- **Nothing remembers the path outside.** The app and the history get the path of the copy, and the event only says how many files came.
- **The copies are foreign**, because others can have written what is in them.
- **An app doesn't choose where they go.** Only an app of SalmOS itself can name a folder, as Files does. A script has no word for it, and what a patch or
  a compiled app says about it is thrown away (`keep_folders`).
- **The second line of the label is from SalmOS.** The first one is a text of the app, so the other has the names of the files and of the window.

### From one window to another

A person drags rows, tasks or letters to another window, or copies them there. `os_core::handing` has the rules, `os-engine/src/handing.rs` acts by them.

- **Only what the hand holds goes over.** There is no way for an app to read another one. The target gets a message with its own fields and doesn't hear
  where it is from. The source hears nothing.
- **Only the person sends `os.hand_over`.** Guests and agents are refused. Its rows are not on the event bus and not in the history, because they
  can be a letter. Only their number is.
- **Mail and chats give only by the hand of the person.** The tool `hand_over` of an agent refuses them. What others wrote in a chat doesn't go to a
  model either when the names don't fit.
- **Foreign stays foreign.** The target gets the sources of the window that it is from, and those of each file. Text that somebody drops into a text field is
  the exception: it counts as typed, like every paste.
- **The name of the target is from SalmOS.** An app can choose the first line of the label, and never the second.
- **A model can only fill in fields.** For entries it answers one question without tools. Everything else than the one message with its fields is refused.
- **Entries that save a file several times are one question.** It shows the end. For an agent, the yes counts for exactly the texts that were in it, and only until
  the model is asked again. When it reads something foreign in between, all other permissions of the run end.

## Shell commands

**Only the person's own commands are free.** Every other shell command, also after a yes, runs in `effects/confine`. Linux keeps it in the
workspace, with an empty home that is gone afterwards, and without the network unless the command asked for it.

- What a computer can do is measured at the start (`Runtime.confines`), and the question says it. A command that can't be confined there although it
  should doesn't run.
- `permissions/commands.rs` has the commands that only read, for the mode Auto. A line that it can't take apart completely isn't one.
- **SalmOS itself has all rights.** Whatever it does with files in the workspace must not follow a link that a command could have made
  (`effects/safe_write.rs`, `effects/reach.rs`).
- **To look first and then open is not enough**, because a link can come in between. `Workspace::inside`, `resolve` and `target` return a `Place`
  whose folder is held open, and `effects/beneath.rs` opens files without following any link (`openat2`). A full path from `Workspace::root` is only good
  to look whether something is there. macOS and Windows have no such call, and nothing confines a command there: it can change all files by itself.
- **What a confined command started ends with it** (`effects/confine/family.rs`), before SalmOS looks at what changed. From Linux 6.12 on, a thread with the same limits finds
  all of it, because Linux lets it end exactly these programs. It is done only when nothing has started
  since the last look, because a program can start its successor and leave.
- **What can't be read is not gone.** `Look.unreadable` has the folders that nobody could look into. A copy with one can't be kept, and Undo of a command leaves their files alone.

## Programs of others

Codex and Claude Code carry out their own steps, so our gate can't stop them. What holds them is `effects/confine`, and `other_agents/` has no way around it:

- **Without a copy and without limits, nothing starts.** `start_other` looks at both again just before, whatever the request says. They write into the copy and
  a private home that is gone afterwards, and nowhere else. So no request can leave something for the next one.
- **Their questions are our questions.** What they ask about becomes `Command::LetProgram`, and the gate decides. Only an agent may send it, with its original code. Changes of files in the
  copy need no question.
- **They have the network**, so a yes for a command is a yes to send something away. After foreign words each command asks, unless it only reads, in every mode.
- **Their settings are ours.** Hooks and servers in a project could start programs before anybody is asked, so Claude Code reads no settings of the folder.
- **The windows are offered on this computer only**, with a new secret for each request (`os-adapters/src/other_agents/offer.rs`).
- **The account stays with SalmOS.** With a plan, Codex gets a copy of who the person is, without the part that gives new access. SalmOS has Codex renew it before a
  request, outside of any (`os-adapters/src/other_agents/account.rs`). A request that could change it could send all later ones to the account of somebody else.
- **SalmOS opens no files for them.** They run while it would, and could put a link in its way. So `fs_ops` is not offered, `check_on_copy` refuses it too, and
  `Branches::out_of_reach` closes the copy for windows, such as Code and Copies, until the work is done.
- **What they started ends with them** (`effects/confine/family.rs`). On a Linux before 6.12, one that hides on purpose can live on, but it can't reach anything anymore: the person
  looks at a new folder with the same files, and keeps files only out of that one (`branches/settling.rs`). This is so for every agent on a copy.
- **What they read by themselves they tell us themselves.** Pages, papers and output of commands count as foreign as they do for our agent, but a program that lies about
  it is not caught. The copy and the limits don't depend on it.

## Agents outside of SalmOS

[An agent that the person started elsewhere](agents.md#agents-outside) isn't confined, because it is their program and not ours. The rules help against mistakes and against somebody who tricks it. A program with
the rights of the person could read the secret of the door, as it could read all files.

- **Closed until the person opens it.** The setting `outside` can be changed only at this computer, no code that an agent wrote can do it, and it doesn't travel to other devices.
- **Always an agent, never the person.** Its messages have the actor of an agent, so everything that only a person decides stays closed. Of the `os.` messages it has only `os.open`, with nothing but the app.
- **The program chose its name**, so it is one short line without hidden letters, and the question says that it is only what it calls itself.
- **At most 8 at a time, and one question for windows at a time**, so none can cover the desktop with them.
- **`LetIn` can't come from outside.** Only `callers/turns.rs` makes it, once for each connection.

## What is never written down

- **A key is never written down.** It goes from an input with stars to the function in `Secrets`. It is in no window, no event and no recording.
- **A private app keeps its words to itself.** Messages to an app with `App::is_private` are on the event bus without what they said, no model
  suggests anything about them, and the next start gets only what `App::keeps` has. News from outside, such as a new mail, comes as `news`
  (`JobResult::News`) and is not stored. `runtime/private.rs` leaves out the words of an agent on every way to such an app, and its timers forget them with a
  restart. A window with `App::is_saving` closes when its last words are on the disk, or with a second click.
- **What a person does on the picture of a page is theirs.** `os.touch` goes past every app and the history, because it can be a password.
- **The words in the agent box** are no event before ++enter++.

## A part of an app in another window

`desktop/parts.rs` opens an app without a window of its own, as `call/letters` for the part `letters` of the window `call`. The tests are in `apps/tests/parts.rs`,
`apps/tests/mail_part.rs` and `drawer/tests/parts.rs`.

- **The app around it only says what to show.** The OS puts the widgets of the other app into the view after the first one has made it, with ids such as
  `os.part:call/letters:send`. No app can make such an id (`check_view`).
- **A click there is a message to the app of the part.** `Runtime::for_part` turns it into one before anything else happens, so the permissions, the event bus and the marks of that
  app count, and not those of the app around it. That app is not marked as foreign either, because it has nothing foreign.
- **What `show` says can come from anybody.** So a part gets the marks of the window around it (`mark_window`). An app from the drawer uses its websites and services without a question only
  in a window that is saved too (`effects/limits.rs`): otherwise an agent could send something away in an address. Viewer keeps to the `folders` of the window around it.
- **Only the person uses these widgets.** Agents write to `call/letters` with the messages that the app has for them. Guests see a part, but not of a private app.
- **No question comes before it shows.** The app learns nothing, and the person sees no more than in the app itself. The capabilities `show_mail` and `show_apps` are in the app drawer.
- **A part leaves nothing behind.** It reads what its app remembers and doesn't keep it, it is not in the history, and there are no parts in parts.
- What an agent says about a conversation is kept in Mail (`sum_up`) and not in the app, because it comes from the letters.

## Files that could be dangerous

**A photo or PDF is never trusted.** `salmos read-picture` reads it in a process of its own with limits (`os-adapters/src/apart.rs`), so that a bad file ends
that process and not the desktop. `salmos read-paper` is the same for the words and the pictures that an agent gets.

**What a PDF or a photo says counts as foreign.** Others made most of them, and a page can have words that no person sees, such as white ones on
white paper. So whoever reads one has read something foreign (`foreign_words` in `origin/files.rs`), wherever the file is from. Texts and office
files without a mark still count as the person's own.

## Where the tests are

`permissions/tests.rs` goes through the rules one by one. `harness/tests/foreign.rs` has pages and files that try to give orders. When you change a rule,
change its test first, and read the sentence that a person will see.
