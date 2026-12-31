# Command line

`cargo run --` starts the program from the repository, and `salmos` is the same program once it is
installed. `salmos --help` prints this list, with the folders that your program uses.

## Update and remove

Only [an installed SalmOS](../get-started/install.md#update-it) knows how to do these.

| Command | |
| :-- | :-- |
| `salmos update` | Look for a new version, and install it after your yes. `salmos upgrade` is the same |
| `salmos update 0.2.0` | The same for the version that you name |
| `salmos update --yes` | Install it without a question |
| `salmos uninstall` | [Remove SalmOS](../get-started/install.md#remove-it), and choose if your files should stay. `salmos remove` is the same |
| `salmos uninstall --keep-files` | Remove only the program, without a question |
| `salmos uninstall --delete-files` | Remove the program and delete your files, without a question |

## Apps for others

For people who write [an app that others can install](../apps/packages.md#make-one).

| Command | |
| :-- | :-- |
| `salmos app new coffee-list` | Make a folder with a small app, its tests and its `salmos.json` |
| `salmos app check` | Run the app and its tests, and compare what it may do with its `salmos.json`. Without a folder it is the current one. A folder with many apps works too, and so does an [address](../apps/packages.md#addresses) such as `ana/apps/trips@v1`. It ends with code 1 when something is wrong, so it works in a GitHub action too |
| `salmos app pack` | Write the package to one file here, such as `coffee-list.salmos`. It takes a folder or an address too |

## Connections

The [connections](../get-started/connections.md) in the App drawer, for people who are in a terminal. Nothing is reached or started here: you do that in SalmOS.

| Command | |
| :-- | :-- |
| `salmos mcp add https://mcp.linear.app/mcp` | Add a server with an address. A name can stand before it, and `--header 'Authorization: Bearer <key>'` after it |
| `salmos mcp add files -- npx -y @modelcontextprotocol/server-filesystem ~/notes` | Add a program. `--env NAME=value` gives it a variable |
| `salmos mcp add '{ "mcpServers": { … } }'` | Add what is in the JSON for another program |
| `salmos mcp list` | Show which ones there are, and what they need |
| `salmos mcp remove files` | Forget one, with its keys |
| `salmos mcp serve` | The other direction: [an agent outside of SalmOS](../agents/from-outside.md) starts this to use your windows. `--data <FILE>` says which SalmOS, and without it the usual one |

If you start SalmOS with `--keys`, write the same after `mcp`: `salmos mcp --keys <FILE> list`. A running SalmOS sees a new one when you open the shelf.

## Skills

For the [skills](../agents/skills.md) of your agent. A SalmOS that is open sees each change at once.

| Command | |
| :-- | :-- |
| `salmos skill add ~/skills/weekly-report` | Show a skill, and add it after your yes. Press `r` to read all of it first. It takes a folder, a `.zip` or `.skill` file, a link, or an [address](../apps/packages.md#addresses) such as `ana/skills/weekly-report`. The same command updates it later |
| `salmos skill add <FROM> --yes` | Add it without a question, also in the place of another one with the same name |
| `salmos skill list` | Which skills there are, and where they are from |
| `salmos skill remove weekly-report` | Remove one |
| `salmos skill new weekly-report` | Make a folder with a new skill, for you to write |
| `salmos skill check` | Look if a skill is right, also for other agents. Without a folder it is the current one |
| `salmos skill pack` | Write it to one file here, such as `weekly-report.zip` |

## The desktop

| Flag | Default | |
| :-- | :-- | :-- |
| `--theme <ID>` | the last one | The id of a [theme](../themes/gallery.md). With `--connect` it changes only your view |
| `--scale <N>` | the last one | How large everything is, from 1 to 8, such as `1.5`. The same as the [scale in the settings](../get-started/display.md), where it stays. With `--connect` it changes only your view |
| `--workspace <FOLDER>` | `./workspace` | The only folder that apps and agents can read and write. The files and folders of the next five flags, and the file with your keys, can't be inside it |
| `--data <FILE>` | `./.salmos/salmos.db` | Open windows, history and the last events |
| `--apps <FOLDER>` | `./apps` | Your apps, in Lua or [WebAssembly](../apps/webassembly.md) |
| `--drawer <FOLDER>` | `./.salmos/apps` | The apps that you saved in the [app drawer](../apps/drawer.md) |
| `--skills <FOLDER>` | `./.salmos/skills` | The [skills](../agents/skills.md) of your agent, one folder each |
| `--builds <FOLDER>` | `./.salmos/builds` | The apps that the agent is making for you, until you install them |
| `--themes <FOLDER>` | `./themes` | Your own themes, one JSON file each |
| `--browser <PROGRAM>` | looks in the usual places | The Chromium or Chrome for the [Browser app](../get-started/browser.md) |

An installed program has its own Lua apps next to it, in a folder `apps`. It can be started from anywhere,
so its defaults are in your home:

| What | Where |
| :-- | :-- |
| The workspace | The folder `SalmOS` in your home |
| Everything below | `~/.local/share/salmos`, or `%LOCALAPPDATA%\SalmOS` on Windows. `XDG_DATA_HOME` counts, if you have set it |
| Open windows, history and the last events | `salmos.db` |
| The copy of your [mail](../get-started/mail.md) | `salmos.mail.db` |
| Your [devices](../devices.md), and the secrets between them. Only your account can read it | `salmos.devices.json` |
| Your Lua apps, beside the bundled ones. One with the same name wins | `apps` |
| The app drawer | `drawer` |
| The [skills](../agents/skills.md) of your agent | `skills` |
| The apps that the agent is making | `builds` |
| Your own themes | `themes` |

## The agent

| Flag | |
| :-- | :-- |
| `--brain settings` | The agent that you [chose in Settings](../get-started/models.md). This is the default without `--env-file` |
| `--brain none` | No agent |
| `--brain demo` | A demo that knows a few requests. `mock` is its older name |
| `--brain http` | A model over HTTP. See the variables below. This is the default with `--env-file` |
| `--env-file <FILE>` | Read the variables below from [a file](#a-file-with-variables) |
| `--brain stdio` | [A program](../agents/programs.md) answers on stdin. Needs `--headless` |
| `--brain replay:<PATH>` | The recorded answers of an earlier run |
| `--record-brain <PATH>` | Write everything that the model sees and says to this file |
| `--keys <FILE>` | Keep the keys for models in this file, and not in the keyring of the computer |

`--brain http` reads these environment variables:

| Variable | |
| :-- | :-- |
| `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY` | Your key for Claude, OpenAI or Gemini. The first one that is there decides who answers |
| `SALMOS_PROVIDER` | Who answers when that is not clear: `anthropic`, `openai`, `gemini`, or `own` for any server with the OpenAI chat format |
| `SALMOS_BRAIN_URL` | The address of another server, such as `http://localhost:11434/v1`. It wins over the keys above. At `https://<resource>.openai.azure.com/openai/v1` SalmOS uses the Responses format of OpenAI, and elsewhere the chat format |
| `SALMOS_BRAIN_KEY` | The key for that server, if it needs one. It gets no other key |
| `SALMOS_MODEL` | The large model. The default is the same as in Settings. Required with `SALMOS_BRAIN_URL`, and at Azure it is the name of the deployment |
| `SALMOS_EFFORT` | How much the large model thinks. Without it, `medium` for Claude and OpenAI, and what the model does by itself elsewhere |
| `SALMOS_BOUNCER_MODEL` | The small model for small tasks, such as [a step for a new letter](../get-started/mail.md#with-the-agent). The default is the same as in Settings, and for another server the large model |
| `SALMOS_BOUNCER_EFFORT` | How much the small model thinks. Without it, `low` for letters, and what the model does by itself on your own server |

The steps of thinking are `low`, `medium`, `high`, `xhigh` and `max` for Claude, `minimal` to `xhigh` for Gemini, and `none`, `minimal` to
`max` for OpenAI and other servers. Not every model knows all of them.

### A file with variables

```bash
# Who answers
SALMOS_BRAIN_URL=https://<resource>.openai.azure.com/openai/v1
export SALMOS_BRAIN_KEY="..."   # `export` and quotes can be there
```

- A variable of the environment wins over the same one in the file, unless it is empty.
- The file is only data. No shell runs it, and `$NAME` is not filled in. Spaces around a name and a value don't count.
- A line that can't be read stops the start. The error has the number of the line and never what is in it.
- The variables are only for the model. Commands that agents run don't get them. The file can't be in the workspace.
- With `--brain settings`, only the keys in the file count, for the provider that you choose on the screen.

## Sharing

| Flag | |
| :-- | :-- |
| `--server <ADDRESS>` | [Share this desktop](../sharing.md), for example on `0.0.0.0:7070`, or encrypted on `quic://0.0.0.0:7070` |
| `--connect <LINK>` | Show the desktop of another computer |
| `--name <NAME>` | With `--connect`: the name that the others see. The default is `guest` |

## Without a window

| Flag | |
| :-- | :-- |
| `--headless` | Read [commands](headless.md) from stdin and print the desktop as text |
| `--size <WxH>` | The size of the screen in pixels, such as `3840x2160`. The default is `1280x720` |
| `--film <FOLDER>` | Save a picture each time the screen changes. Its name is the time in milliseconds |
| `--run <COMMAND>` | Run this command. Can be repeated. The program ends after the last one |
| `--allow-permit` | With `--brain stdio`: the commands count as yours, so they can also [answer questions](../agents/programs.md#who-the-program-is) |
