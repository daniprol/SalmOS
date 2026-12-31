# Inside: the agents

*For people who read or change the code. [Working with the agent](../agents/overview.md) shows it from the outside, and
[The tools](../agents/tools.md) lists what an agent can call.*

## Where it is

Everything is in `os-engine/src/harness/`. The rest of the engine hardly knows that agents exist: they send messages and commands like
everybody else.

| File | What it does |
| :-- | :-- |
| `task.rs` | Leads a request from its first question to its end. Start here |
| `think.rs`, `prompt.rs` | What the model sees, and the call on a background thread |
| `code.rs`, `around.rs` | The code of the app in the prompt, unless it is long, and what else is there: windows, apps, files |
| `calls.rs`, `tools.rs` | Carry out the calls that it answers with |
| `trying.rs` | `patch_window`: first in a copy of the app, then in the window. The copy itself is `builds/checks/rehearsal.rs` |
| `edits.rs` | `fs_ops edit`, also for Word files |
| `follow.rs` | Waits until everything is done that an app does because of a call |
| `queue.rs`, `pause.rs` | Whose turn it is, stop, pause |
| `helpers.rs` | Agents that an agent starts |
| `seen.rs` | What a run knows of files and code, so that it overwrites nothing newer |
| `seen_rows.rs` | The same for each row of an open table |
| `conversation.rs`, `memory.rs`, `progress.rs`, `steps.rs` | What people see of it, and what is remembered |
| `modes.rs`, `undo.rs`, `costs.rs` | Modes, taking back a run, limits for money |
| `../skills/` | The [skills](../agents/skills.md) of the agent: the folder, the tool, updates |
| `just_did.rs` | What the person changed last by hand in a window |
| `entries.rs`, `found.rs`, `handing.rs` | Entries from dropped files and from rows whose names don't fit, and the tool `hand_over` |
| `going_on.rs`, `line_changes.rs`, `foreseen.rs` | "Go on with the rest": the question, new lines for a file, and what the messages for an app would do |
| `going_on/cells.rs` | The same for the cells of a column |
| `../other_agents/` | [Codex and Claude Code](#agents-of-others) |
| `../callers/` | [Agents that run outside of SalmOS](#agents-outside) |
| `ideas.rs` | Ideas for what to do next, when the person asks for some |

`os-core/src/agent.rs` and `run.rs` have the types. The way to a real model is an adapter: see [Models](outside.md#models).

## Three tiers

| Tier | Code | Rule |
| :-- | :-- | :-- |
| Reflexes | The app's `update` | No model |
| Quick questions | `os-core/src/quick.rs`, `ideas.rs` | One question to a model without tools, only when the person asks for something. The answer has a fixed form |
| Architect | `task.rs` | A large model with tools, only when a person asks, chooses an idea, has made a scheduled task, or agreed to a work that goes on |

**There is one quick question for all.** `Brain::quick` takes what it is about (`Quick`) and a state, and the answer has one of three forms: up to three ideas,
which do nothing by themselves, a list of changes, or cells for a table. SalmOS checks and makes these. No caller gets a free text. An app never brings its own call of a model, and
a new use is one more `Quick` with its instructions, so costs, limits, errors and the choice of the model stay in one place.

**"Go on with the rest" is a usual run with another first turn.** `going_on.rs` asks the quick question `Quick::GoOn` instead of the large one. The answer becomes calls: `ChangeLines` for an open
file, `send_message` for every other app. So the mode, the gate, costs, marks and Undo are the usual ones, and no app knows about it. When the answer doesn't fit, the same run goes on with the
architect, who gets `just_did` too.

**Files and rows become entries in the same way.** `entries.rs` asks `Quick::Entries` once for each file, up to four at a time, with its words or the pictures of its pages. For rows
whose names don't fit, the model sees the names and the first eight, and answers with one pattern such as `{ "name": "{First} {Last}" }`. SalmOS fills it in, so that
a thousand rows cost as much as one and no value goes through the model. Then plain code looks for accounts that can't be right and days with two readings.

**An app that says what an entry has takes files and rows.** `handing.rs` gives a window without `takes` its entry `add` when `app.fields` has it, so a new app needs no line for it.
`system_prompt.md` has an example of such an app, with `fields`, `gives` and `tells`, because that is how a new app works with all others.

**An agent never copies rows by writing them.** `hand_over` names a widget and a target, and the names where they differ. The error for names that don't fit lists both sides, so that the next try is right.

- **What the person did comes from the history**, not from the keys. `just_did.rs` reads the changes of the last hour that the person made in this window, puts what belongs together into one, and
  leaves out what others did. It is only data in every prompt.
- **The question shows the end, not each step.** An app such as To-do saves after each message. `foreseen.rs` sends the messages that are left to a copy of the app, which can't do anything, and collects the
  texts that it would write. The question shows the last one, and the yes counts for exactly these texts, once. Another text is a new question.
- **The same copy finds messages that miss.** When they change nothing, or take away a row that the person has just added, they aren't sent, and the architect does it.
- **All of it is one step for Undo**: `History::join_run` gives the changes of the run one `seq` when it ends. After a no, what the app did already is taken back.

**Filling a column is "Go on with the rest" for cells.** `documents/table/by_example.rs` finds out what plain code can do, and which rows are examples. Only the others are in the question, `Quick::Fill`, and its answer becomes
one call, `FillCells`.

- **The answer has only cells and numbers of rows.** So it is short, a wrong one can't get anywhere else, and SalmOS writes the quotes of a CSV file. A row that the person changed in the meantime is left out.
- **A formula in the answer is refused**, because it could read other places than the person thinks. The formulas of the person are copied without a model.
- **A doubt goes to its own cell.** The same word can be in many rows, so `Unsure.beside` has the other cells of the row.

**No model watches.** SalmOS once asked a small model after each action. The buttons came when nobody wanted one, cost money all day, and sent windows
to a provider without a request. So ideas come only for a key. The one exception is a switch in Mail that is off at first.

**What the ideas are about is gone when the window changes.** `after_action` forgets them, and an answer that comes too late is not shown. What the person
selected goes to the model with `os.suggest`, which is not kept in the history, and to the agent as the `input` of the request.

**No model is called in the loop.** The brain runs on a background thread, and its answer comes back in `tick`.

**Nothing about the person is learned.** `Settings.about_you` is a page that they write themselves, and `AgentRequest.about_person` has it in each request.

- It counts as the person's own words, so nobody else gets a word into it: `permissions.rs` refuses `os.setting` for it without a question, and
  the page in Settings ignores what an agent types there.
- Runs for others go without it (`AgentPrompt.for_guest`, builds, reviews, answers), because their words leave the desktop.
- It stands right before the request. Further up, GPT-6 Luna forgot it in half of its letters.
- `system_prompt.md` has the number of the page in Settings, and a test compares both.

## A run

**Every request is a run.** It belongs to a conversation: a window, the desktop, a scheduled task, or [a work](#work-that-takes-weeks). Everything that follows from a run
carries its id, in `Step.run`, and nobody guesses which run is meant.

`Runtime::drive_agent` takes every run as far as it can, and is called again after every message and every finished job. Nothing in it
waits. A run goes around like this:

1. The model gets the request, the live window with its messages and its code, the names of other windows, apps and files, the steps so
   far, and earlier requests of this conversation.
2. It answers with calls. They run in order. The first one that fails ends this round.
3. A call counts as done when everything that it caused is done.
4. Back to 1 with the results, until the model uses `reply`. One beside calls that only read files doesn't count, because it can't know yet what is in them. The limit is 30 rounds, or 80 for a build.

Each step goes into the journal *before* it runs (`agent_steps` in the database). After a crash, a step without a result shows where the
run was. It isn't repeated: nobody knows how far it got, and doing it twice can be worse than not at all.

## Rules

- **Conversations are the unit of order.** Runs of one conversation wait for each other, all others go on at the same time (`queue.rs`). At most
  four brains think at once, and one of these places is kept for what a person waits for.
- **Helpers are runs too.** An agent starts them with a tool and waits for their replies. They have no helpers, at most 6 start at once and
  12 for a request, and all that counts for a run, such as Stop, Undo and the token limit, counts for its helpers.
- **No agent overwrites what it didn't see.** Nothing is locked. A run remembers a hash of each file and of the code of each window as it saw
  them last. If somebody else changed one since, its write, delete or patch fails, and it looks again. The data in a window doesn't
  count, because it changes with every key.
- **No agent writes into the wrong row.** Two can work in one table, so a change elsewhere in it doesn't matter. But an agent names cells, such as `E4`, and
  when somebody puts in a row, `E4` is another cell. So a run also remembers a hash of each line of an open table that it reads. Its change fails when
  the lines at that place aren't those any more. The same counts for an edit of the text of a CSV file, because a formula in it names cells too.
- **No round for what is known already.** Each question to a model costs seconds, much more than anything that SalmOS does. So the request comes with
  the code, the windows and the files, a call answers with what the model would look at next, such as the new widgets, and the field `reply` of the last call
  ends the run. A new tool should do the same.
- **Every patch is tried first.** `trying.rs` runs it in a copy of the app with every widget used once, and only what goes well there reaches the
  window. The copy has no way to the web, to other windows or to the person's files, only copies of a few. Of an Excel or Word file it has the text. What it finds is told to the model with the code
  that it sent, and `old` repairs a part of that. When SalmOS only suspects something, such as a choice that gets lost, it says so at most twice in a run and then
  makes the change, because it can be wrong. An error is never let through.
- **A paused agent starts nothing.** The check is at one place, in `task.rs`, before the next model call or tool.
- **A scheduled task gets no rights from the clock.** `runtime/schedule.rs` gives it to the agent like a typed request, and what needs a yes
  waits for the person. Only the person makes tasks. For everybody else `os.schedule` is a question.
- **A mode belongs to a conversation or a run**, and only the agent itself has one. Code that it wrote keeps the rules of
  [everybody else](safety.md), also when it was written in YOLO.
- **An agent never gives itself work.** Code that it wrote can ask the agent something only when a person just used it.

## Work that takes weeks

What it is for people: [the page for them](../agents/long-work.md). `os-core/src/matter.rs` has the types, `runtime/matters.rs` the life of a work, `matters/waking.rs` what wakes
it, `matters/window.rs` its window, `matters/deciding.rs` what the person says about it, `harness/rounds.rs` the tool `wait_for`, and `apps/agents/works.rs` the page and the part `work`. The code says *matter*, because
*work* is everywhere.

- **The agent works in rounds, and each round is a normal run.** A run ends with `wait_for`, and SalmOS starts the next one in the conversation `matter:3`. Between them there is no
  agent, only a record in the store.
- **The record has all that the next round needs**: the goal in the person's words, the steps, a note of the agent, what it waits for, and whose words it has read. A
  conversation keeps only 12 requests, and a work can have more.
- **The person begins it.** `wait_for` is refused in a run that no person asked for, unless it is about a work that they agreed to. What they agreed to is in `Matter.agreed`, and only
  something wider needs a new yes.
- **A round that nobody asked for has the mode Ask and the marks of all earlier rounds**, so a note can't carry the words of a stranger past the gate.
- **Plain code compares.** A wait is a day, a file, or an event that an app has in `tells`. A new kind of event needs nothing in the harness: the app tells it. The engine tells
  the letters for Mail, so they count without a window.
- **Nothing gets lost while an agent works or is paused.** What happens goes to `woken_by`. `given` says how much of that the running round has seen.
- **What the window says about a work is a part of the app Agents.** The code around it is the agent's, and could say anything.
- **A round that ends without a word about what is next is not trusted at once.** Small models say "I drafted an answer" and forget that somebody has to write back. While a step is open
  the agent hears that once, and only then the work is over.

Nothing in the record but `window` and `saved` belongs to one computer, so another device of the person could go on with it. For that, one device at a time would have to be the one that wakes
the agent. The looks of files in `files` are times and sizes of this computer, so the first look at another one would wake it once for nothing.

## Agents of others

[Codex and Claude Code](../agents/other-agents.md) can do a run instead of our agent. `other_agents/mod.rs` has what is different, and [the adapter](outside.md#agents-of-others) speaks with them.

- **A run with a program is a usual run on a copy.** It has a `Brain` of its own (`Run.program` has its name), and all others share one. The brain lives as long as the run, because the program remembers
  what it did.
- **Its calls to windows are the usual tool calls**, with the same journal, gate, marks and Undo. It may change windows, unlike our own agent on a copy, because it has no other way to do that.
- **Its own steps are only told.** They stand among the others in the list, and SalmOS learns from them which foreign words it read.
- **It has more rounds**, 400, because each of its calls is one. The limits for money and tokens stop it in the middle of its work. Tokens from the cache don't count there, because such a program sends all it knows with each call.
- **It starts no helpers of ours and waits for nothing.** It has its own.

## Agents outside

[An agent that the person started elsewhere](../agents/from-outside.md) is a *caller*. `callers/mod.rs` begins with what is different, and [the door](outside.md#the-door) is how it comes in.

- **A visit is a usual run**, in the conversation `caller:<id>`. Its task has no brain. It takes the next call of the caller, and rests as `Wait::Caller` when there is none
  (`harness/visiting.rs`), so it doesn't count as an agent at work. A visit ends with the tool `done`, after two minutes without a call, or after 400 calls. The next call begins another.
- **The first step of a new caller is ours**: `ToolCall::LetIn` becomes `Command::LetIn`, which asks in every mode. The answer is an `os_core::Scope`, and it belongs to the connection, not to the name.
- **`callers/access.rs` has what it may use.** An app with a capability that reaches other windows, the web, mail or a shell is never offered. A patch can't add a capability, so a caller
  can't get further by changing an app.
- **It counts as one that has read foreign words from the start**, because nobody knows what it has read. For the same reason a yes for one file stays for the visit, although it looks at more.
- **Whoever ends it ends the access.** Stop, the setting, `os.end_caller` and closing the window all lead to `Access::Over`, and the caller has to connect again to ask.

## Skills

`skills/` has all of it, `os-core/src/skill.rs` the format, and `os-adapters/src/package/skill.rs` reads one from a repository.

- **The model sees one line for each.** A request has the names and descriptions, 12,000 letters at most together, and `use_skill` reads the rest. A request
  that begins with `/name` has it as its first step. A skill is always the result of a tool, never a part of the instructions, so nothing that a stranger
  wrote stands there, and a cache of the instructions stays valid.
- **A skill gives no right.** No rule in `permissions.rs` knows about them. `allowed-tools` is shown nowhere as a promise and allows nothing.
- **Whose words it has is known.** One from somebody else has their mark, and `use_skill` gives it to the run, as for a web page. The person can say that they
  have read it. That is a hash of all of its files (`Note.trusted`), so it ends with every change.
- **A question names the skill, but not in its own words.** `question/read.rs` takes the title from the id and the owner from the address of the repository, so a skill can't
  call itself something else there. One from a link keeps the name of the website, because trust in it counts for all of that website.
- **Only the person decides which there are.** The folder is outside of the workspace. An agent writes a new one into `skills/` in the workspace, and the
  person adds it.
- **Agora tells old versions nothing about skills.** `Search::skills` says that whoever asks knows them, because SalmOS 0.5 would refuse the whole list for a
  kind that it can't read. `Publish::files` has the names of the files, for a server that can only read files by their name.
- **The folder is the truth.** `SkillShelf::refresh` looks at it before each request, because the command line and an editor change it too. A skill that can't
  be read is shown with the reason and never used.

## Work on a copy

`branches/` has all of it. The code says *branch*, people read *copy*.

- **Work on a copy never touches the real files.** An agent on a copy reads and changes only the folder of that copy, next to the workspace, so
  there it asks nothing. `Runtime::workspace_of` decides which files a request means. When the copy is missing, that is an error, and never the
  person's files instead.
- Only the person can keep the changes, as one step in the history. A file that they changed too is their decision. Nothing merges two
  versions.
- Windows and services have no copy, so the agent can't change them meanwhile.
- Several attempts (`attempts.rs`) are runs with a copy each, and the run of the request compares them.

## Agents with fewer tools

Three kinds of runs use the same machine with less in their hands:

| Run | Has | Doesn't have |
| :-- | :-- | :-- |
| The agent of a build (`builds/agent.rs`) | The files of the build, `check_app`, `plan`, `reply` | Windows, the person's files, commands, helpers |
| The agent that reviews an app (`reviews/`) | `list` and `read` for the code of this app, and `reply` in a fixed form | Everything else. The app doesn't run |
| The agent that answers somebody else's (`people/answering.rs`) | `list` and `read`, in the folders chosen for this contact, and `reply` | Everything else. It can't tell what it never saw |

**A review is advice and nothing else reads it.** The code is the words of a stranger, and can talk to the model. So no rule asks what a review said,
and the run has nothing that could do harm. What can be known without a model, the OS does itself: `reviews/files.rs` checks that every new line was
read, and `reviews/answer.rs` takes the quoted lines out of the code and says which lines were too long to read. A `Review` belongs to a hash of
the code and of what the app wants to do, so other code has none.

## What it has for each kind of task

An agent does a task fast and right when it has three things: a tool that does it in one call, what it needs to know *before* the first answer, and a check that tells
it what went wrong. This is the list that we go through when a task is slow or fails:

| Task | Tools | Knows from the start | Finds its mistakes with |
| :-- | :-- | :-- | :-- |
| Change an app | `patch_window` | Code, state, widgets and messages of the window in front. What a patch can't reach in this app | The try on a copy, and `old` for repairs |
| Make a small app | `patch_window` with `new_window` | All widgets and commands, what a good small app has, the names of the files | The same |
| One window that shows and changes what several apps have | `patch_window` with `new_window`, after it read all the files in one answer | "One window for a goal" in the instructions: how each kind of file gets into a window, and three functions for tasks to use as they are | The same. The copy has the text of the Excel and Word files, and a `Document` that the app never opens is a mistake |
| Letters in such a window | The same, then `inspect_ui`, `read`, `sum_up` and `write_draft` in the part, such as `call/letters` | `"mail": "connected"` in the request, and `parts` in the answer of `patch_window` | |
| A PDF, a photo or an app from the drawer in such a window | `patch_window` with a `Part` | The names of the files, and `"parts"` in the request: which apps offer some, and what `show` means | An unknown app or part is an error that names those that there are |
| Make a large app | `start_build`, then files, `check_app` and tests | The goal, the samples, all files of the build in every round | `check_app`, its own tests, and the person's trial |
| Answer a question | `fs_ops` with `read` and `find`, `inspect_ui` | The window, the names of files, windows and apps | |
| Read PDFs, photos and scans | `fs_ops` with `read` and `look`, all files in one answer | The names of the files | Pages without words are named, and come as pictures |
| Sort, move, rename, write files | `fs_ops`, many calls in one answer | The names in the folder and in each folder in it | Errors that say what is there instead. Undo and the bin |
| Tables, documents, code | `fs_ops edit`, or the messages of the open app | The lines and cells that the person sees | Hashes of files and rows, `run_command` for tests |
| Open, arrange, remind | `send_message` with `os.*` | Which windows are open, all apps, the time | The new state in the answer |
| Look something up | `read_page`, and `browser` when the person wants to see it | | |
| Services and other people | `find_tools`, `use_service`, `ask_people` | Which ones are there | |
| What the person wants done in their way | `use_skill` | The name of each skill, and what it is for | |
| Long jobs | `plan`, `start_agents`, `work_on_copy` | | The person looks at the copy |

What is always needed is in the instructions, because they are nearly free: a provider keeps them, and reads them again for a tenth of the price. What only one app needs is
a note below its code (`code.rs`) or comes with an error. What is long and rare belongs into a skill, which costs one more round when it is used.

A skill has to earn its place. We tried two to come with SalmOS. With the one for a weekly review, each review has the same form and place. The one for tidying a folder made a
small model worse: without it, the model read all files and sorted them right, and with it, it followed the steps, read less and left files behind. So only the first one is there.

## What the model learns

`system_prompt.md` is the text that teaches a model SalmOS. The list of widgets and commands in it comes from `lua/dsl.lua`, so a new widget is
known at once. There are more texts for builds, for programs, for the small model, for the agent that reviews an app, and for the agent that answers others. The headless command
`instructions` prints what a model gets.

Texts for models stay in English, whatever the language of the person. The line `LANGUAGE` says in which one to answer.

## Costs

`costs.rs` stores every call, adds up the money and stops the agents at the limits of the person: 5 dollars a day, 50 a month and a million tokens for one
request, until they change it. A limit is checked before each question, so the last answer can go a little over it.

## Trying it without a model

| Brain | For |
| :-- | :-- |
| `MockBrain` | Tests, with fixed answers |
| `demo` | People without a key. It knows a few sentences and makes real calls |
| `replay` | Plays a recording again |
| `stdio` | [Any program](../agents/programs.md) can be the model, also another agent |
