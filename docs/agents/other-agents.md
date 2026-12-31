# Codex and Claude Code

You can give a request to Codex or Claude Code instead of the agent of SalmOS. They see and use your windows like the usual agent, and
they work on [a copy of your files](copies.md), always. At the end you look at what they changed, and keep what you like.

SalmOS calls Claude Code *Claude Agent*, as Anthropic asks for programs of others.

!!! note
    This needs Linux 5.19 or newer. Only there can SalmOS make sure that they change nothing but the copy, so it doesn't start them
    anywhere else.

## Get one

Open **Settings** and go to the page **Agent**. Below **Other agents**:

1. **Get it…** writes a command into Terminal, and you start it with ++enter++. It needs [Node.js](https://nodejs.org) 22 or newer, and
   about 400 MB for each. The program goes into the folder where SalmOS keeps its settings, in a version that was tried with it. A Codex
   or Claude Code that you already have stays as it is.
2. Say who pays:

| | A key | Your plan |
| :-- | :-- | :-- |
| Codex | From OpenAI, the same one that SalmOS can use | **Sign in…** writes the command for it into Terminal, and the rest happens on the page of OpenAI |
| Claude Agent | From Anthropic, the same one that SalmOS can use | Not in SalmOS. Anthropic's terms leave open whether other programs may use it |

When you are signed in, Codex uses your plan and not the key.

## Ask it

Click on the mode in the agent box, and choose **Let Codex do it**. The box shows the name for this conversation, until you click on the
++x++ next to it. Now ask as always. Without an agent of SalmOS, the box takes one of these by itself.

![Codex asks in the agent box if it may run a command, with the buttons Allow for this request, Allow once and Deny](../images/other-agents.png){ width="420" }

- **It uses your windows as SalmOS does**: it can change an app, send it something, ask for a new one, read a page or use a connected service. Your
  mode counts for all of it, and Undo takes it back in one step.
- **It works on the files with its own tools**, in the copy. It doesn't ask about these changes, because you decide at the end.
- **It asks before a command or a page from the web.** **Allow for this request** counts for all of its own steps until it is done, and in the mode Auto it
  doesn't ask about commands that only read. After it has read something from elsewhere, it asks about the others in every mode.
- **You see each step** in the app [Agents](../get-started/apps.md#agents), and what it used in [Usage](../get-started/models.md#what-it-costs). Your
  [limits](../get-started/models.md#what-it-costs) stop it too. With your plan, SalmOS counts no money.
- **Stop** ends it together with everything that it started.

It doesn't see the settings, extensions and connected servers that you have in your own Codex or Claude Code. It does read a `CLAUDE.md` or
`AGENTS.md` in your folder.

## What to know

- What it reads goes to the company that makes it, as with the model that you choose for SalmOS. It can read your whole copy, but
  [private files](copies.md#what-is-not-in-a-copy) aren't in it.
- **It has the network**, because it can't work without it, and so do its commands. That is why it asks before a command although your files are safe.
- **Its commands can read its key**, or for Codex an access to your account that ends after some days. So look at a command before you allow it.
- A Codex or Claude Code that you start yourself, outside of SalmOS, can use your windows too: see [Agents outside of SalmOS](from-outside.md).
