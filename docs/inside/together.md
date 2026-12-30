# Inside: other computers and people

*For people who read or change the code. The pages for people are [sharing](../sharing.md), [your other computers](../devices.md) and
[People](../get-started/people.md).*

There are two ways between computers, and they have nothing in common:

| | A live connection | A letter |
| :-- | :-- | :-- |
| For | A window, a workspace or a whole desktop, now | Something to read later: words, a question, an app, an invitation |
| Goes | Directly from one computer to the other | Through the small server, sealed |
| Code | `os-adapters/src/net/` | `os-adapters/src/online/`, `os-engine/src/people/` |
| Types | `os-core/src/share.rs`, `remote.rs`, `version.rs` | `os-core/src/people.rs`, `online.rs` |

## Live connections

```text
viewer                                   host
HELLO { name, token, wire }      ──►     checks the token, which decides the role and the part
                                 ◄──     WELCOME { host, title, role, salmos, wire }
SUBSCRIBE { pictures }           ──►
                                 ◄──     PICTURE { name, picture }
                                 ◄──     SNAPSHOT { version: 1, desktop }
                                 ◄──     PATCH { version: 2, ops }
GOT { version: 2 }               ──►     sends more when enough of it has arrived
DISPATCH { message }             ──►     checks the role, replaces the actor
```

The host sends its widgets once, and then only what changed. The viewer draws them itself, in its own theme. Nobody can say who they are in a message: the host puts
the actor there, from the connection.

- **The host has the only truth.** Its rules decide, and its apps run. There is nothing to merge.
- **Every connection has the same rules.** WebSocket and QUIC only carry packets, in `net/wire.rs`. Roles, names and limits are above that, and the
  tests run with both. QUIC is always encrypted, and the link has the fingerprint of the certificate. WebSocket is not.
- **There are three roles.** A viewer watches. An editor uses apps. An owner is the person at another computer of their own.
- **Two people who type at once both keep their words.** An input sends the text that it had before (`was`) with each change, and
  `runtime/typing.rs` puts the change into the text of now. Apps and Lua never see it.

### Few bytes

A letter in a note is about a hundred bytes. The way there, on the side of the host:

1. `DesktopServer::publish` only leaves the latest desktop of each part (`net/published.rs`). The main thread, which draws, does no more than that.
2. For each viewer, `net/catching_up.rs` compares what it has with what is there now (`net/diff.rs`). There is no queue, so a slow viewer skips what happened
   in between. It gets something new only while less than 64 KB are on the way, which it says with `GOT`.
3. A changed letter in a long text is an `edit`, and a list that scrolled sends only its new lines (`splice`).
4. **Large pictures leave the desktop.** They go before it, each once, as PNG if they have few colors and else as JPEG. The desktop has two numbers in place of
   the pixels (`remote/pictures.rs`). After a picture there is a rest of 50 ms.
5. `net/packing.rs` zips each packet.

- **Each packet is zipped on its own.** One zip for the whole connection would save more, but the length of a packet would then say if its words were
  on that screen before. A guest who types could use that to find out what somebody else has there.
- **A computer of your own that nobody looks at gets no pictures** (`Stay::watch`). It only has to know if an agent asks something.
- **`wire` is the number for all of this**, and both sides use the lower one. It goes up when there is a new kind of packet or `PatchOp`, never for a widget or a field.
  HELLO, WELCOME and pairing are always plain text. With `wire` 0, which is SalmOS 0.6.0 and older, the host sends `simple_diff` as plain JSON, with the pixels in it.
- **What is unpacked has a limit**: 1 MB at the host, 64 MB at the viewer, and 4096 by 4096 pixels.

### Two versions

The two sides can have different versions of SalmOS, because nothing updates itself.

- **A viewer keeps the JSON of the host as it is**, also what it can't read, so the next patch always fits. `remote/reading.rs` in `os-core` makes
  widgets out of it. Only what is unknown is missing: a widget becomes a sentence, an icon a question mark, and an unknown style the usual one.
- **A question that isn't understood completely has no answers.** It is written again and compared with what arrived. A field that this
  version doesn't know could be the one that matters.
- **Only add.** A new field in `Desktop` or in anything below it has a default, is left out while it has that default, and means "as before" then. Never change what a
  field means, and never take one away: give the new thing a new name. A test reads a desktop that the public 0.6.0 sent and loses nothing.
- **Don't send something else to an older version.** There is one desktop for all. If a new field of a question changes what a yes means, that rule isn't enough for
  0.6.0, which shows the question without it. Then the host has to empty the id for those.
- Apps, patches and saved windows are read strictly. There, an unknown word is a mistake.
- So a package says which SalmOS it `needs`. `Package::read` takes it anyway, because the server and an author have to read it, and
  `Package::fits` refuses it where somebody uses what is in it: on its page, and again in the engine when it is kept, tried or updated.

## Sharing a part

- **Whoever is invited sees only their part.** An `Invite` is for the desktop, a workspace or a window. `Scope::part_of` (`os-core/src/share.rs`) cuts a
  `Desktop` down to it, and names every field, so a new one needs a decision there.
- The engine keeps the invitations (`runtime/sharing.rs`), `os-bin/src/sharing.rs` gives them secrets and links, and `net/hub.rs` and `net/connection.rs` check each message against
  them. An invitation ends with its window, and all of them end with SalmOS.
- **A guest of a part sends no `os.` message**, with one exception: `os.edit` and `os.look` for a document that is in their part (`Scope::allows`). The app says which file
  that is, and the change goes through the same gate as every other.
- With **Use it with me** the person also agrees that the app saves what guests change (`question/grants.rs`). All else of a guest asks as before.
- **A window from another computer runs over there.** `visits/` shows the tree that arrives and sends back what the person does. No widget of it can send an `os.`
  message here, and it is neither in the session nor in the history. A document in it is open only over there: its lines come with the tree, and `Runtime::pass_to_host`
  sends back what is typed and which lines the screen needs.

## Workspaces

- **A workspace is a list of windows and a folder.** `desktop/spaces.rs` says which windows are on the screen, and `Space::windows` is the only place that says where
  one belongs. Windows about the whole computer, such as Settings and Mail, belong to none.
- The commands of its apps get the path of its folder before anybody checks them (`effects/space_files.rs`), so guests can't reach other files.
- A joined workspace is one too, with a `host` and without a folder (`visits/space.rs`).
- **A workspace in one file is a package.** `desktop/space_package.rs` writes the windows as the session does, and gives them new ids when somebody opens them. Windows
  about the whole computer are left out on both sides.

## Computers of the same person

- **The engine doesn't know the network of the devices.** It keeps their names and says what the person wants (`DeviceWish` in `runtime/devices.rs`).
  `os-bin/src/devices` does it with `net/pairing.rs` and `net/stay.rs`, and is the only one that sees the desktop of another computer: it shows it in place of the own
  one, or adds its questions to it.
- **A second screen is a list of windows** with `Window.screen` (`runtime/screens.rs`), so each window is on one screen.
- **Three words are enough to pair**, because they never go over the network. SPAKE2 makes a long secret out of them on both sides, and somebody in between has one guess
  for each try. From then on, both know each other's certificate.
- What a device may do is in [Whose wish is it](safety.md#whose-wish-is-it). The secrets are in `salmos.devices.json`, and never in the engine.

## People and letters

`os-engine/src/people/` keeps a `Circle`: contacts, groups, and what was said. It stays on this computer.

- **A signature is the only proof.** There are no passwords. The keys of the person are in `os-adapters/src/online/identity.rs` and nowhere else. Who somebody is, is their
  key: a name can change, and a server could lie about it. What the server gives back counts only with the right signature.
- **A letter is sealed before it leaves.** The server sees from whom to whom, when, and how long it is.
- **Agents of two people exchange letters and nothing else.** A `PeerMessage` is all that one SalmOS says to another. What arrives is foreign content.
- **Both have to say yes** before anything but the wish to know each other arrives.
- **The agent that answers can tell only what it may read.** It has `list` and `read` in the folders of that contact (`people/answering.rs`). By default the person sees
  each answer before it goes.
- An agent asks others freely only when the person named them, and it has read nothing foreign before (`permissions/people.rs`).

## The small server

`os-server` is a program of its own, with [a page for those who run one](../reference/server.md).

- **It only makes things findable.** It keeps apps, cards of people and sealed letters (`os-core/src/online.rs`). It never runs an app, never sees a desktop and
  never calls a model. SalmOS works without it.
- **One program, two homes.** All of it is in `crates/os-server`, which gets SQL, web pages and the time from outside. `os-server/src/local.rs` gives it those of a
  computer, and `server/cloudflare`, a small workspace of its own, those of Cloudflare.
- **The website is plain pages.** `os-server/src/site.rs` fills Askama templates, so each page is complete without a script. What an author wrote
  goes through the escaping of the templates, never around it. Cloudflare gives out the pictures itself.
- **The code of an app stays in its repository.** The server reads `salmos.json` there itself, and keeps what it says. A row in `apps` is one
  place in a repository, `Address::id`, so many apps can share one.
- **It says which files were checked, and not which apps are good.** `os-server/src/checks.rs` keeps the marks of one account on GitHub, `CHECKER`. Everybody gets the whole list,
  so nobody has to tell the server which app they look at. A listing has the fingerprint of the files that the server read, and publishing never waits for a check.
- **An old SalmOS sees only what it can read.** `Search::folders` says that the program knows addresses with a folder or a version.
  Without it, the server leaves those apps out.
- **Only the key that made a card can delete it.** The wish has a field that nothing else has which people sign. Cards are public, so
  otherwise somebody could send a card that they found as a wish to delete it.
- **An account on GitHub is what the server says, and nobody else.** `os-server/src/github.rs` asks GitHub, without a secret and without rights. It is never in a card or a
  letter, where people write what they want: `Circle.accounts` has it by the key of the person. Publishing needs one, and talking to others doesn't.
