Get it with `salmos update`, or install it with the command in the
[README](https://github.com/daniprol/salmos#quick-start). Your files, open windows and settings stay.

This version connects SalmOS with other people and with your other computers.

**If you share with somebody, update both computers.** Version 0.3.0 can't open what 0.4.0 shares, and only says that the
connection is closed.

## New

- **[People](https://daniprol.github.io/SalmOS/get-started/people/)**: choose a @name and find others by name, by @name or by
  their GitHub account. You can write to each other, and your agents can ask theirs. Signing in with GitHub is optional.
- **[Share a window or a workspace](https://daniprol.github.io/SalmOS/sharing/)** with one link, instead of the whole desktop.
  A workspace has windows, files and a talk of its own, and can be saved as one file.
- **[Your other computers](https://daniprol.github.io/SalmOS/devices/)**: join them with three words. Open the desktop of one
  from the other, answer its agent, use a laptop as a second screen, or take your settings along.
- **[Discover](https://daniprol.github.io/SalmOS/apps/drawer/#discover)** in the App drawer lists apps that people published,
  and you can publish yours from a repository on GitHub. The list is still empty.
- **[Apps from others](https://daniprol.github.io/SalmOS/apps/packages/)** show what they may do before you get them, stay in
  their folders and websites, and can be updated. You decide about each update.
- **[Work on a copy](https://daniprol.github.io/SalmOS/agents/copies/)**: the agent tries something risky on a copy of your
  files, and you choose what to keep.
- **[Make an app](https://daniprol.github.io/SalmOS/apps/builds/#make-an-app-from-a-task)** from something that the agent has
  done for you, to do it again without a model.
- **[Apps in WebAssembly](https://daniprol.github.io/SalmOS/apps/webassembly/)**, with a kit for Rust and the example Earth.
- A new **logo**: a salmon in the shape of an S.

## Fixed

- Guests who share a desktop can go back in its history, but can't end for good what somebody else did.

## Good to know

- People and Discover use a [small server](https://daniprol.github.io/SalmOS/reference/server/) on the internet. It doesn't know who
  you are until you choose a @name, sign in or publish. Everybody can see your card. Messages are sealed on your
  computer: the server sees who writes to whom and when, but not what. You can also use a server of your own, or none.
- The server doesn't connect computers. Between two homes, sharing needs a VPN or an open port.
- The programs are not signed, so Windows or a virus scanner may ask about them.

## Not tested yet

- Signing in with a real GitHub account to the end, and publishing an app from a real repository. GitHub was replaced by
  a stand-in in our tests.
- Sharing and devices between two physical computers. We used two networks inside one computer.
- The new parts by hand on Windows, where only automatic tests ran, and macOS at all.
- Agents that ask each other with a real model.
