# Packages

An app goes from one computer to another as a **package**: the code, and one text that says what it is, which
version it is and what it may do. Themes can be packages too.

There are two ways to have one, and both have the same content:

- a repository on GitHub, with a file `salmos.json`. People install it as `ana/trips`.
- one file such as `trips.salmos`, for a mail, a chat or a website.

A plain Lua file works too. It has no version, so nobody can see that there is a newer one.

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
| `may` | The most that the app may ever do: [capabilities](rules.md#the-app-table), and tools of services such as `github.list_issues` |
| `tags` | For the shelves of the drawer, such as `["travel"]` |
| `news` | What is new in this version. Without it, SalmOS reads the first part of `CHANGES.md`, below the first line that begins with `## ` |
| `data` | What the app [remembers](rules.md) at first: some fields of its model |
| `files` | The text of other files. In a repository you don't need it |

The app gets only what is in its own `app` table **and** in `may`. So a mistake in the code can't give it more.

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
