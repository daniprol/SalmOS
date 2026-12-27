# Packages

An app goes from one computer to another as a **package**: the code, and one text that says what it is, which
version it is and what it may do. Themes can be packages too.

There are two ways to have one, and both have the same content:

- a repository on GitHub, with a file `salmos.json`. People install it as `ana/trips`.
- one file such as `trips.salmos`, for a mail, a chat or a website.

A plain Lua file works too. It has no version, so nobody can see that there is a newer one.

## Make one

```console
$ salmos app new coffee-list
$ salmos app check coffee-list
Coffee list 1.0
  may       nothing outside of its window
  folders   none
  websites  none
  tests     2 passed
Ready to publish.
```

`new` makes a folder with an app that works. Change `app.lua`, and write what it needs in `may` in `salmos.json`.
`check` starts the app without a desktop, uses every widget, runs [your tests](builds.md#tests) in `tests.lua` and
says where the app and `salmos.json` don't agree. Files in the folder `samples` are there when it is tested. It can't check
an app with the capabilities `desktop` or `web`.

Then push the folder to a public repository on GitHub, or make one file of it with `salmos app pack`. An app that you
have in the [app drawer](drawer.md#share-an-app) already can become such a folder with one click.

## A package in a repository

```text
trips/
  salmos.json
  app.lua
  CHANGES.md
```

```json
{
  "id": "trips",
  "name": "Trips",
  "version": "1.2",
  "about": "Plans a trip and its costs",
  "may": ["fs_write"]
}
```

| Field | |
| :-- | :-- |
| `id` | Letters from `a` to `z`, digits, `-` and `_`. Don't change it later |
| `name` | For people |
| `version` | Any text. Each new version needs another one |
| `about` | What it is good for, in one line |
| `kind` | `app`, which is what you get without this field, or `theme` |
| `entry` | The file that it begins with. Without this field it is `app.lua` or `theme.json`. For a [compiled app](webassembly.md#share-it) it is the program, such as `trips.wasm` |
| `may` | The most that the app may ever do: [capabilities](rules.md#the-app-table), tools of services such as `github.list_issues`, folders as `folder:Trips` and websites as `site:api.open-meteo.com` |
| `tags` | For the shelves of the drawer, such as `["travel"]` |
| `news` | What is new in this version. Without it, SalmOS reads the first part of `CHANGES.md`, below the first line that begins with `## ` |
| `data` | What the app [remembers](rules.md) at first: some fields of its model |
| `files` | The text of other files. In a repository you don't need it |

The app gets only what is in its own `app` table **and** in `may`. So a mistake in the code can't give it more.

To publish an update, change `version` and push. Everybody who has the app sees it under
[Updates](drawer.md#updates).

SalmOS reads the newest commit of the main branch. The repository must be public.

## A package in one file

It is the same JSON, with the code in `files`:

```json
{
  "id": "trips",
  "name": "Trips",
  "version": "1.2",
  "may": ["fs_write"],
  "entry": "app.lua",
  "files": { "app.lua": "app = { title = \"Trips\", ..." }
}
```

The [app drawer](drawer.md#share-an-app) makes such a file. A file in it that is no text is written as
`{ "base64": "..." }`, such as the program of a [compiled app](webassembly.md).

A package can have up to 12 MB.
