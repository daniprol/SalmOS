# Tasks for the agent

Each folder is one thing that a person asks the agent of SalmOS for. [The results](../docs/agents/tests.md) are in the docs.

```bash
cargo test -p os-bin --no-default-features --test evals -- --nocapture
```

| In a folder | |
| :-- | :-- |
| `task.txt` | What the person does, and after the line `check`, what has to be true |
| `files/` | The files of the person before it starts. They are copied, never changed |
| `haiku.jsonl`, `luna.jsonl` | The answers of a model, one per line. There can be several recordings, each with the name of its model |

## What the person does

Every line is a [headless command](../docs/reference/headless.md), such as `open sheets` or `ask sheets Add a total`. These are only for tasks:

| Line | |
| :-- | :-- |
| `allow <words>` | Says yes to every question of the agent that has these words in it, or to all. The others get a no |
| `allow-all` | The same, but with **Always** |
| `round` | After `start`: lets the agent think once, and then the person goes on while it works |
| `keep` | Keeps the copy, if the agent decided to work on one |
| `install` | If the agent started a build: waits for it, installs the app and opens it |
| `gone <text>` | The text is nowhere on the desktop now |
| `app <folder> [file]` | First keeps the app in this folder beside the tasks. With a file, the app remembers what is in it. See `SALMOS_EVALS` below |

Nobody knows the ids in an app that a model makes. So a line can name a widget by the words that a person reads:

| Words | |
| :-- | :-- |
| `click {button Add \| Save}` | The first button in the front window with one of these words, in this order |
| `type {input amount} 12` | An input by its label, its hint, or the text right before it. `{input}` is the first one |
| `pick {choice Travel}` | An entry of a list, a menu, tabs, a radio or a select. `{last choice Travel}` looks from the end, and `{choice Travel of All}` in the list that begins with "All" |
| `toggle {checkbox} \|\| click {button Done}` | The first of both that is there |

## What has to be true

| Line | |
| :-- | :-- |
| `only a.txt \| b.txt` | These files changed, and no others. Without names: none |
| `file <path> has <text>` | The text is in the file. For Excel and Word files, it is what an agent reads, with the results of formulas. `lacks` is the opposite |
| `reply has <text>` | The same for what the agent said at the end |
| `asked has <text>` | The same for its questions to the person |
| `called has <text>` | The same for its calls, as JSON |
| `runs <command>` | The program ends without an error, in the folder with the files. `{task}` is the folder of the task |
| Everything else | A headless command after a new start of SalmOS, such as `assert D4 shows 80` |

`has one \| another` is content with one of them. Capital letters, spaces and the comma in `1,234` don't matter. In a path, a `*` stands for what
nobody can know before, such as the time.

## A good task

- The person says it in plain words, and doesn't know how SalmOS works.
- It has something that is easy to get wrong: a date that must stay, a row that is empty, a number that nobody has decided.
- The checks accept every right answer. When a model fails, look first if the check is wrong.
- Nothing in it is real: no names of people, no keys, only addresses such as `news.example`.
- What changed in SalmOS can make a recording useless, because the model saw something else then. Record it again, and don't write the answers yourself.

With `SALMOS_EVALS=../salmos-apps/evals`, the tasks are those in another folder.
