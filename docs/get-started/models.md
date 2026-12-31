# Connect a model

SalmOS starts without a model. Open **Settings**, go to the page **Agent**, and choose who the agent is.
It is ready at once, without a restart, and SalmOS remembers it. On the same page you can set up
[Codex and Claude Code](../agents/other-agents.md), which work on a request instead of it.

## With a key

For Claude, OpenAI and Gemini you need a key, and you pay the provider for what you use.

1. Get a key from the provider. The page shows the address.
2. Paste it in the field **Key** and press ++enter++. You see only stars.
3. SalmOS asks the provider whether the key and the models are right. This costs nothing.

### Two models

SalmOS uses a large model that works on your requests and has [ideas](../agents/overview.md#suggestions) when you want some, and a small one
for small tasks: [a step for each new letter](mail.md#with-the-agent), if you turn that on, and
[background work near a limit](#what-it-costs). For each of them you can choose:

- **The model.** Any name that the provider knows works, not only those that the page lists.
- **How much it thinks.** *Usual* is a good start. More thinking takes longer and costs more. Not every model knows every step,
  and the provider says so when one doesn't.

When the small model gives no answer for a letter, such as after a wrong name, your work goes on without it. You get one short note,
and the page **Agent** says why. SalmOS doesn't ask another model instead.

### Azure

The models of OpenAI at Azure (Microsoft Foundry) work too:

1. Choose **OpenAI**, and write `https://<resource>.openai.azure.com/openai/v1` as the address, with the name of your
   resource. `https://<resource>.services.ai.azure.com/openai/v1` is the same.
2. Write the names of your deployments as the models. SalmOS can't check them before the first request, because Azure lists only the
   models that exist, and not those that you deployed.
3. Enter the key of your resource. SalmOS never sends your key for OpenAI there, neither a saved one nor the one from `OPENAI_API_KEY`.

### Where your key is kept

| Your computer | The key goes to |
| :-- | :-- |
| Has a keyring: the Keychain on macOS, the Credential Manager on Windows, GNOME Keyring or KWallet on Linux | The keyring, under the name `SalmOS` |
| Has none, such as a server or a container | `~/.config/salmos/keys.json`, a file that only your account can read |

The page says which one it is before you enter the key. SalmOS never shows the key again. It is not in the
windows, the history or a recording, and neither the agent nor the apps can read it. A shell command of
an agent can't reach the file where SalmOS [confines it](../how-it-works/permissions.md#shell-commands). On other
computers it can, if you allow the command.

Each server has a key of its own. When you change the address, SalmOS doesn't send the saved key to the new server, and the page
asks for another one. The old key is there again when you go back to the old address.

`--keys <FILE>` keeps the keys in a file of your choice, also when there is a keyring.

If you have a key in `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or `GEMINI_API_KEY`, SalmOS uses it once you
choose that provider. A key that you enter in Settings wins.

## A model on your own computer

Any server with the OpenAI chat format works, for example [Ollama](https://ollama.com) or LM Studio.
Choose a model that supports tool calls.

```bash
ollama pull qwen3
```

Then choose **Your own server** in Settings, write `qwen3` as the model, and press **Connect**. The address is the
one of Ollama. Change it for another server.

## What it costs

The app **Usage** shows what the agent used today and this month, for each window and each model. The money
is an estimate: SalmOS counts the tokens that the provider reports and takes the public prices of 25 December
2026. The bill of your provider decides. A model without a known price shows a `?`, and one on this computer
costs nothing.

**Settings**, **Agent** has three limits. An empty field means no limit.

| Limit | At the start |
| :-- | :-- |
| Dollars a day | 5 |
| Dollars a month | 50 |
| Tokens a request | 1,000,000 |

- From 80 % of a limit on, work that nobody waits for, such as after a timer, uses the small model.
- At 100 % the agent stops, also in the middle of a request, and has no more ideas. **Go on today
  anyway** in Usage lets it work until midnight.
- A limit is checked before each question to the model, so the last answer can go a little over it.
- Without a known price, only the limit for tokens counts.

You can also pause the agent in Usage. It keeps its requests and goes on when you say so.

For the bill itself, also set a limit at your provider.

## Without a key

`--brain demo` is a small demo. It understands a few sentences and answers with real changes to
the desktop. The [tour](tour.md) uses it.

## From the command line

Write the model and its key in a file, and start SalmOS with it. Then Settings can't change them:

```bash title="azure.env"
SALMOS_BRAIN_URL=https://<resource>.openai.azure.com/openai/v1
SALMOS_BRAIN_KEY=...
SALMOS_MODEL=gpt-6-luna
SALMOS_EFFORT=medium
```

```bash
salmos --env-file azure.env
```

For Claude, OpenAI and Gemini, the line with the key is enough: `ANTHROPIC_API_KEY=...`, `OPENAI_API_KEY=...` or `GEMINI_API_KEY=...`.
Keep the file out of the workspace, where agents can read, and out of Git. For a script, `salmos --brain http` takes the same
from environment variables. [All variables](../reference/command-line.md#the-agent) are in the reference.

## What the model gets to see

!!! warning "Your data leaves your computer when the model runs somewhere else"
    - With each request, the model gets the content and the code of that window, what it did there before, and the names of your other
      windows, your apps and the files in the workspace. With its tools it can also read other windows and these files.
    - When you ask for [suggestions](../agents/overview.md#suggestions), the model gets the content of the window in front, and what you
      selected in it. It gets nothing before you press the key.
    - A request also has what you changed last by hand in that window, at most 12 changes of the last hour, so that the agent knows what "like this" is. When you
      choose [Go on with the rest](../agents/overview.md#go-on-with-the-rest) or [fill a column](sheets.md#fill-the-rest-of-a-column), the model gets the content of up to four other open windows too. Never of Mail, SalmIRC, or files that
      probably have keys or passwords.
    - What you wrote on [the page about you](../agents/about-you.md) goes along with each request and each suggestion.
    - What you copy goes to a model only when you turned on **Watch the clipboard** on that page. See
      [The clipboard](#the-clipboard).

Only one thing goes to a model without a request from you, and only when you turned it on: each new letter in
[Mail](mail.md#with-the-agent), for its next step.

## The clipboard

You can copy and paste between SalmOS and your other programs. The agent sees nothing of that, unless you
open **Settings**, **Privacy** and turn on **Watch the clipboard**. It is off until you do. Then:

- When you copy a text in any program and ask the agent something in the next ten minutes, it gets the text with your request.
  So you can say *Translate what I copied*.
- When you ask for [suggestions](../agents/overview.md#suggestions) in these minutes, the model gets it too, and may offer something for it, such as *Explain this error*.
- SalmOS keeps only the latest text, in memory and never on the disk. The history of events notes how long it
  was, and nothing else. A trace that you record with `--record-brain` does have it, like all that the model saw.
- Guests don't get it when they ask the agent, and neither do [scheduled tasks](apps.md#scheduled).
- One word that mixes letters, digits and signs looks like a password, and SalmOS leaves it out. That is a guess:
  a password made of normal words goes to the model like any other text.

Pictures and files that you copy are ignored.

## Your own program as the model

A program, a script or another agent can play the model over a pipe, without any key. See
[Drive SalmOS from a program](../agents/programs.md).
