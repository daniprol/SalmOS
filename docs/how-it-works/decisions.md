# The decisions

*For people who ask "why not simply …?". Each entry says what we chose, why, what it costs, and what we said no to.*

Most of these had a good alternative. Where a reason could change one day, that is written down too.

## The desktop

### A program in a window, not an operating system to install

SalmOS runs on the Linux or Windows that you have. You can try it beside everything else, and remove it with one
command.

**Price:** it can't manage your Wi-Fi or start your other programs in its own windows. The name promises more than that.

**Said no to:** an image that starts a computer. It would need drivers, updates and a lot of trust, before anybody
could find out if the idea is good. It could come later, because the engine doesn't care what is below it.

### Widgets as data, with a fixed list

Apps choose from about thirty widgets. They can't bring their own, and can't draw freely.

**Why:** a widget that everybody knows can be drawn in each theme, read by each agent, sent to each computer and tested without a screen. A
free canvas would be a picture again.

**Price:** a new kind of widget needs a change in SalmOS itself. We began with ten and added only what a real app needed, such as
the terminal, the chat log and the chart.

### Parts of apps are built in, and never copied

Number cards, form fields, badges, and find and replace come with SalmOS. An app uses them by name, and an agent can change how the app uses one, but not
the part itself. A combination of widgets is written in Lua, and only what needs its own drawing or dragging in Rust.

**Why:** in a test, a small model wrote the same app nine times: with widgets only, with built-in parts, and with parts that it copied into the app.
With widgets only, there were three different calendars, and numbers that broke over two lines. Built-in and copied parts both gave apps that looked alike and tidy,
but copying took about twice as long, added a hundred lines to each app, and the model changed none of them. A copy would also never get better
together with SalmOS.

**Said no to:** a place to share single parts, where every app brings code of somebody else, and parts in WebAssembly, which would be a widget
that no agent can read.

**Price:** who wants a part that SalmOS doesn't have builds it from widgets, or asks for it. We add one when at least two apps need it.

### Our own drawing, on the processor

SalmOS lays out and paints its widgets itself, with [`vello_cpu`](https://crates.io/crates/vello_cpu) for the shapes and letters.

**Why:** eleven themes, from Windows 95 to manga, must look right down to the pixel, and exactly the same in tests and on every computer. Without a
graphics card there is nothing that differs between two machines. The screen of a desktop changes little, and only what changed is drawn again, so the
processor is enough.

**Price:** more own code, and something that moves over the whole screen costs a lot, above all in 4K. An app can have
[small animations](../apps/commands.md#a-clock), and the OS itself hardly has any: the
[outlines around what the agent changed](../apps/patches.md#see-what-changed) fade in and out, and nothing in the window moves.

**Said no to:** a finished framework for user interfaces. Each of them brings its own look and its own idea of state, and we
would have worked against both. The web as the surface was no choice either: a browser below every window is what we wanted to
avoid.

### Screen readers get the widgets, not a second description

What a [screen reader](../get-started/screen-readers.md) says comes from the same widgets and boxes as the picture, through [AccessKit](https://accesskit.dev).

**Why:** a program that paints its own letters is silent for a screen reader. Most apps here are written by agents or by other people, and nobody would keep a second
description of them up to date. The widgets are data already, so every app can be read without knowing about it.

**Price:** it is only as good as the words of an app. A picture without a label stays without one, and SalmOS doesn't guess what it could mean.

**Said no to:** a field in each widget with words only for screen readers. It would be empty in most apps, and nobody who sees would notice a wrong one.

### One box for everything, on one key

++ctrl+k++ opens a box in which you search, start apps and talk to the agent.

**Said no to:** a field for questions in every window, which took space from all of them for something that you need now and then. A second
palette on another key, because nobody remembers which is which. A chat docked at the side, because the conversation would
become the main thing and the windows a decoration.

### Popular themes, not one look

Which look is beautiful is your decision. The themes are plain data, and [you can make one](../themes/make-your-own.md) in a JSON file. All icons
and drawings are our own, and the fonts are free ones.

**Price:** every new widget has to be checked in eleven themes. Tests do a large part of it.

## Apps

### Lua for apps

**Why:** it is small, forgiving and easy to lock up. Language models write it well. It has no build step, so a change is there in the same
moment.

**Price:** mistakes show up when the code runs. That's why the messages for them are written with care, and why
[builds](../apps/builds.md) test an app before you see it.

**Said no to:** a language of our own. It would have been a nice toy, and no model would have known it.

### WebAssembly as a program that reads and writes JSON

An app in Rust or Go is a normal program: one JSON object comes in, one goes out, then it ends. It starts again for each message.

**Why:** all that it knows is in its model, so undo, saving and reading by agents work like in Lua. Other languages need no kit of ours.

**Price:** starting takes a fraction of a millisecond each time, and the model travels as text. So data of many megabytes never goes into
it. For a question about a large file, the program runs once more beside the desktop, and only then it can open files: those that it named,
and that SalmOS allowed.

**Said no to:** a command that hands out a file in pieces. Every app would have had to put them together again, and no library that reads
files would have worked. Also to the component model with its own interfaces. It is the more modern way, and today it needs tools and
generated code for each language.

### Patches on top, not a new file

When an agent changes an app, the old functions stay below and the new ones call them.

**Why:** the change is small, readable and easy to take away. Parts that it doesn't know go on working.

**Price:** many layers get hard to follow. Then an agent can replace a function completely, or
[build](../apps/builds.md) the app anew.

### Apps in JSON packages, from GitHub or a file

There is one format, for a repository, a file, Agora, a workspace and your settings.

**Why:** one reader to check, one list of what an app may do, on every screen the same.

**Said no to:** zip files, because it is easy to hide something in them and hard to write a safe reader. A
marketplace that keeps the code, because then we would be responsible for it. The code stays in the repository of its author.

### A package says which SalmOS it needs

An app for a newer SalmOS is refused with a sentence that says so. SalmOS writes the version of the author into it.

**Why:** the error in Lua about an unknown widget looks like a mistake of the author. Now people know what helps.

**Price:** an app that would work on an older SalmOS is refused too, until its author writes a lower number. An update of SalmOS costs less time than an app that breaks later.

**Said no to:** a list of the widgets and commands that came with each version. SalmOS could find the right number itself, but somebody would
have to keep that list right for ever. Also to **Get it anyway**: half an app with an error is not what anybody wanted.

### An address on GitHub says everything

`ana/apps/trips@v1` has the repository, the folder and the version. People paste it into SalmOS, Agora keeps it, and the
command line reads it. There is no number, no register and no list of the apps in a repository.

A branch goes on, and a tag or a commit stays. Two folders are two apps, and two versions of one folder are one app.

**Why:** everybody who has seen GitHub can guess it, and one small file in `os-core` reads it for all of them.

**Said no to:** any commit that GitHub knows. It shows the commits of copies of a repository under the name of the original, so
`ana/apps@…` could be the code of somebody else. A commit has to be in the main branch, or be the last one of a branch or a tag.

**Price:** a commit in the middle of another branch doesn't work, and neither do names with spaces or accents.

### A mark for exact files, and no word such as safe

[Checked by SalmOS](../apps/drawer.md#checked-by-salmos) belongs to the hash of the files. A [review by your agent](../apps/drawer.md#a-review-by-your-agent) says what it found and
where, without a verdict. Neither gives an app a right.

**Why:** a mark for an app would go on to its next version, which nobody has seen. And whoever reads "safe" stops looking at what
the app may do, which is the part that SalmOS can enforce.

**Said no to:** a check before an app can be published, because one person can't look at everything, and waiting helps nobody. Sharing the
reviews of agents, because then somebody could send in good ones for their own app.

**Price:** most apps have no mark, and each new version loses it.

### Nothing updates itself

SalmOS looks once a day if your saved apps have a new version, and shows what is different. You take it or you don't. The same goes for
SalmOS itself, which doesn't even look by itself.

**Why:** an app that was harmless when you got it can be sold to somebody else next year.

**Price:** some people will stay on an old version for too long.

## Agents

### Agents are users, not a layer above

An agent sends the messages that you send, and passes the gate that you pass. It has a few tools of its own, such as reading a web page, and no
back door.

**Why:** a rule that holds for everybody has to be right only once. And everything that you can do is there for an agent at once, without
somebody building it a second time.

### Asking, with three modes that belong to a conversation

[Ask, Auto and YOLO](../agents/modes.md) count for one conversation and end with it. There is no switch for the whole desktop.

**Why:** "I trust it with this" is a sentence about one thing. A global switch stays on by mistake.

### No model decides what is safe

Auto uses a fixed list of commands that only read. What isn't on it asks.

**Why:** a model that can be talked into deleting files can also be talked into calling it safe. A list is boring, and you can read it.

**Price:** it asks about `git status`, which looks harmless and isn't always.

### Remember where words came from, instead of filtering them

**Why:** filters for "ignore your instructions" fail as soon as somebody writes it in another way. Where something came from is a fact.

**Price:** more questions after reading the web. A stricter version, in which an agent can do nothing at all any more after reading something
foreign, was too much: it would have made reading the web useless.

### Nothing is locked

Several agents and you work at the same time, on the same files. Whoever wants to overwrite something that has changed since they looked has to
look again.

**Said no to:** locks. A lock that an agent forgets would keep you out of your own file.

### Work that goes on waits in plain code

For [a claim that takes weeks](../agents/long-work.md) the agent works in rounds. Between them it is gone, and SalmOS compares what happens with what the agent said it waits for.

**Why:** a model that looks every hour costs money all day and reads letters that are none of its business. A comparison costs nothing, and the person can read in one line what will wake
the agent. Apps say in `tells` what can happen in them, so all apps can be waited for in the same way, and a new one needs no change in SalmOS.

**Price:** the agent hears only of what it named. When the insurance writes from another address, only the day on which it looks again helps. That is why it is told to always name one.

**Said no to:** rules that people write, such as "if this, then that", and an app for goals. A work begins with a sentence and is a window as everything else.

### Skills in the open format, as words and nothing else

A [skill](../agents/skills.md) is a folder with `SKILL.md`, as other agents use it. Your agent sees one line about each, and reads the rest when it needs it.

**Why:** people have such skills already, and can take theirs along. A hundred of them cost no more to think about than a few.

**And a skill can't allow anything.** The format has a line for tools that need no question. SalmOS doesn't follow it: whoever writes a text for
your agent would otherwise decide what it may do on your computer. A skill of somebody else counts like a web page until you say that you read it.

**Price:** a skill that you didn't mark as read brings more questions than in other programs.

### Copies as plain folders

[Work on a copy](../agents/copies.md) copies your folder. When you keep the result, files that you changed too are your decision.

**Said no to:** git below your files, which would need explaining to everybody who has never used it, and special file systems, which exist only on some
computers. Mixing two versions of a file line by line, because a wrong mix looks right.

**Price:** space and time. Above 2 GB there is no copy.

### Agents of others, on a copy or not at all

[Codex and Claude Code](../agents/other-agents.md) can do a request instead of our agent. They speak an open protocol, ACP, and get the windows as tools of one MCP
server, so nothing in SalmOS is made for only one of them.

**Why a copy:** such a program carries out its steps itself, and asks only because it is polite. The system can keep it in a folder, and nothing else can. So there is
no way to start it in your own files, not even in YOLO.

**Said no to:** starting it on computers that can't confine it, with a warning. Using the sign-in of a Claude plan, because Anthropic's terms leave open if a program like ours may.

**Price:** they work only on Linux, need Node.js, and their commands have the network.

### Agents outside come in through one door

[A Claude Code in your terminal](../agents/from-outside.md) can use windows of SalmOS over MCP, the protocol that such programs know for their tools. ACP, which SalmOS speaks with the ones
inside, is for the program that leads, and here that is the other one.

**Why so few tools:** the agent has files and commands of its own. From SalmOS it needs what only SalmOS has, the windows. Each call is a usual step of an agent, with the
same check, marks and Undo, so there is no second set of rules.

**Why the question comes each time:** a name proves nothing, and a permission that stays would count for the next program with the same name too.

**Said no to:** letting it in from other computers. A setting that remembers who may come in. Mail, pages and services, because what is sent can't be undone.

**Price:** one question for each time that you start the other program, and more of them for files than with your own agent.

### Any model

Claude, OpenAI, Gemini, and every server that speaks the format of OpenAI, also on your own computer. SalmOS speaks to them directly
over HTTP, without the libraries of the companies, in [one place](../inside/outside.md#models) that also counts the costs and keeps the keys.

**Price:** we have to follow the changes of three formats.

## Safety

### The Linux kernel keeps commands in place

Commands of an agent run with [Landlock](https://docs.kernel.org/userspace-api/landlock.html) and seccomp, in your folder and without
network.

**Why:** both are in the kernel already. Nothing has to be installed, and no administrator is needed.

**Said no to:** containers and `bubblewrap`. Some systems block what they need, and then nothing would protect you, on exactly the computers
where nobody notices.

**Price:** there is nothing like it yet for Windows and macOS in SalmOS. There, the question says so.

### Some things only a person does

Sending a letter, installing an app, keeping a copy, publishing, answering a question, changing the mode. In every mode, also in
YOLO.

**Why:** these leave your computer, or stay. Undo doesn't reach them, or they decide about everything that comes afterwards.

### The list of private files is a help, not a wall

SalmOS recognizes names such as `.env` and asks before an agent reads them. It doesn't claim to know every secret. The page about
[permissions](permissions.md#the-limits-honestly) says so, because a protection that people overestimate is worse than none.

## Files and memory

### Documents that the desktop holds, not the apps

A window names a file. SalmOS has its lines, shows those in view, and changes them in steps that hold both the old and the new lines.

**Why:** one idea gives an editor its undo, its saving, work by several people, and agents that change a file while you type in it. No app
has to solve this again, and a long file costs no more than a short one.

**Price:** an app can't read each key. It hears that something changed.

**Said no to:** a library for editing that merges everything by itself (a CRDT). There is always one computer that has
the truth, so a step only has to find its lines.

### Our own colors for code

A small reader in Rust, with a table entry for each language.

**Why:** it reads files of strangers inside the desktop, so it should be neither C code nor large. It works on parts of a file, and
in a web page too.

**Price:** it knows words and texts, and not what a program means.

### Your normal files

Notes are text files in a folder. Every other program can open them.

**Said no to:** a database as a file system, made for agents. It would have given us undo and copies for free, and taken your files away
from all other programs.

### One SQLite file for the rest

**Why:** it survives a crash, and you can read it without SalmOS.

**Said no to:** building the desktop again from all events that ever happened. It sounds elegant. But the code of apps changes here all the time, so
the same events wouldn't give the same desktop. SalmOS saves how things are, and keeps both sides of each change for undo.

### Your Excel or Word file, changed in place

`os-xlsx` changes the few places of an `.xlsx` file that you changed, and copies the rest as it is. [Sheets](../get-started/sheets.md) saves this way, reads the new file again, and keeps it only when it shows the same. `os-docx` does
it with the paragraphs of a `.docx` file, for [Write](../get-started/write.md).

**Why:** the usual way is to read a file into a model and write the model back. What the model doesn't know is gone. We changed one cell in more than 300 test files of
Apache POI that way: one library lost something in 249 of them and another in 171, such as charts, pictures or comments. In place, nothing was lost.

**Price:** each kind of change has to know every place in the file that it touches. Where that isn't sure, SalmOS says no instead of guessing. And you don't see
everything that is in your file.

**Said no to:** saving a copy without the things that got lost. People would notice weeks later.

### One history for all

**Why:** when an agent changes a file, an app and a window for one request, that is one thing for you.

**Price:** ++ctrl+z++ takes back the latest step of the whole desktop, and not always the one in the window in front. The arrows in the
taskbar say which one it is.

## Other people and computers

### One computer has the truth

A shared window runs on the computer of its owner. The others see it and send messages.

**Said no to:** copies on every computer that find together later (CRDTs). For a text this works well. For the state of any app, with code
that changes, nobody can say what the right mix is. For two people in the same input we do put the letters together, because there it is clear.

**Price:** when the owner's computer is off, the window is gone.

### Two ways to connect, one set of rules

WebSocket goes through every tunnel. QUIC is encrypted without any setup, because the link contains the fingerprint of the certificate. Both only carry
packets, and know nothing about roles.

**Said no to, for now:** a service that connects two homes. It has to be paid, protected and explained. You need a VPN or an open
port instead, and that is the largest gap in sharing today.

### Widgets over the network, and pictures only for pictures

Others get the widgets once, and then only what changed: the letter that you type, the line that is new. Their computer draws it.

**Why:** a letter is about a hundred bytes. A video of a screen needs that many thousand times, is never as sharp, and an agent can't read it.

**Said no to:** a format of our own instead of zipped JSON, which would hardly be smaller, and a video format for moving web pages. They go as separate pictures.

**Price:** a web page with a film in it needs far more than everything else, and shows at most about 20 pictures a second to others.

### Different versions see what both know

When somebody with a newer SalmOS shares a window, an older one shows all that it knows, and a line in place of the rest. It says who has to update.

**Why:** two people never update on the same day. One new icon must not cost the whole window.

**And half a question gets no answer.** If this version doesn't understand all of what an agent asks, it shows the question without **Allow once**.

**Said no to:** translating the desktop for each older version, or sending a video instead. Both would be a second way that nobody tests enough.

**Price:** the older one misses something until it updates.

### A small server that knows little

It lists apps and people, and keeps sealed letters for two weeks. There are no passwords: a signature proves who you are.

**Said no to:** stars, reviews and ranking by a model. Running apps or agents on the server. Storing the code of apps.

### Agents of two people send letters

The agent of a colleague can ask yours a question. A separate agent answers it, one that can only read the folders that you chose for this person. By default you see
each answer first.

**Said no to:** agents that negotiate and agree on something by themselves. Nobody could say afterwards who promised what.

## The web, mail and chat

### A real Chromium, shared by all windows

**Why:** the web is made for it. Everything else fails on some page that you need.

**Price:** it is by far the largest thing that SalmOS needs, and it has to be installed. All windows share one, in its small version when there is one.

**Said no to, for now:** the young engines written in Rust. In our tests, one of them crashed on an ordinary mail, and another one would have run
inside of SalmOS, where a page that hangs takes the desktop with it. This is the decision that we would like to change most.

### Mail that lies on your computer

A list or a search asks the copy here. Threads in the background bring it together with the server.

**Why:** it is fast, and works on a train.

**And only you send.** An agent writes drafts. A letter can't be taken back, and it carries your name.

### Other windows can show an app, and not read it

A window for a call can have the conversation in it, the contract as a PDF, and the state of the shop. These are parts of Mail, Viewer and Cloud Status. Each app says which parts it has, and
the code around them never gets a word of what is in them.

**Why:** the letters belong beside the contract that they are about. But agents write such windows, and anybody can publish one, so their code must not see a mailbox.
And an app that can already show a PDF or ask Cloudflare doesn't have to be built again for each window. Where the data are files, no part is needed: a window reads and changes the same file.

**Said no to:** apps that ask each other for data, because then one can send away what another was trusted with. The agent connects them. **To** giving apps the letters after a question. Nobody can judge that once and for all. **And to** whole web pages inside of other windows: a page wants the width of its own
window, and what a person needs from it are mostly a few facts and the way back to it.

### In a chat, the agent is a guest

It sees only conversations that you switched on, asks before each message, and its words begin with `[AI]`. The other people there didn't
choose to talk to a model, and networks such as [Libera.Chat](https://libera.chat/policies/) want them to be asked.

### A fixed list for GitHub, Google Calendar and Gmail

Which tools exist, and which of them only read, is written in our code. A service also says that about itself, but we don't ask it.

**Price:** a new tool needs a new version of SalmOS.

### Any other server, but you decide what only reads

You can connect everything that speaks MCP. Nobody has checked these servers, so what one says about itself is only a hint for you: its tools ask each time
until you say that they only read. That yes is for the tool as it was. When the server changes it, it is gone.

A program of yours starts only after you saw its command, and with all of your rights.

**Why:** a list of ours would never have the one that you need.

**Said no to:** a sandbox for these programs. Most of them are there to reach your files, your browser or another program, and a sandbox that lets this
through would only look safe.

**Price:** more questions at the start.

### One question for all that an app reads at a service

An app that shows your account needs four or five tools, and it asked about each. Who gets five questions in a row stops reading them. So
there is one, with the list, as when you sign in somewhere with another account. What changes something still asks each time.

**Price:** you can't allow the errors and refuse the databases in the question. You can do that in the app drawer, with a box for each tool.

### You write the page about you, and the agent doesn't

The agent reads one page about you with each request. It never adds to it.

**Why:** a memory that learns by itself also learns wrong things, and words of strangers, and nobody checks it. One page you can read in a minute.

**Price:** you copy a sentence when the agent should remember something.

### A PDF is words for everybody, and a picture only for the agent

An app that reads a text file can read a PDF with the same command, and gets its words page by page. Photos and scans go to the model as pictures.

**Why:** with one way to read them, every app and every task gets it, also those that were written before. And words cost less than pictures and are
exact: a model never misreads a number that it gets as text.

**Said no to, for now:** a program of our own that finds the letters in a photo. The models see well enough, and it would be another large part.

## The code

### Two halves that don't know each other

`os-engine` and `os-adapters` both know `os-core`, and never each other.

**Why:** the desktop can be tested without a screen, network or model, and a page in a browser can use it with other wiring.

### Five traits, and no more

A trait in Rust is a promise that there can be several of something. There are several kinds of apps, screens, stores, connections and
models. Everything else exists once, and is a plain function.

**Why:** code that you can follow with a finger is read more often. People and models both work better with it.

### No `unsafe`

The compiler refuses it in the whole workspace. Where the system needs it, as for confining a command, a library that many others use does it.

### Tests that never wait

They use a fixed clock, a stand-in for the model and a desktop drawn into memory. None of them sleeps. So they fail when something is
wrong, and only then.
