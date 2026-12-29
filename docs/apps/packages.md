# Packages

An app goes from one computer to another as a **package**: the code, and one text that says what it is, which
version it is and what it may do. Themes can be packages too.

There are two ways to have one, and both have the same content:

- a repository on GitHub, or a folder in one, with a file `salmos.json`. People install it as `ana/trips` or
  `ana/apps/trips`. See [addresses](#addresses).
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
  needs     SalmOS 0.7.0 or newer
  tests     2 passed
Ready to publish.
```

`new` makes a folder with an app that works. Change `app.lua`, and write what it needs in `may` in `salmos.json`.
`check` starts the app without a desktop, uses every widget, runs [your tests](builds.md#tests) in `tests.lua` and
says where the app and `salmos.json` don't agree. Files in the folder `samples` are there when it is tested. It can't check
an app with the capabilities `desktop` or `web`.

Then push the folder to a public repository on GitHub, or make one file of it with `salmos app pack`. Many apps can share
one repository: `salmos app check` at its top checks all the folders in it that have a `salmos.json`. An app that you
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
| `needs` | The first SalmOS that can use it, such as `0.7`. See [below](#which-salmos-it-needs) |
| `may` | The most that the app may ever do: [capabilities](rules.md#the-app-table), tools of services such as `github.list_issues`, folders as `folder:Trips` and websites as `site:api.open-meteo.com`, or `site:*` for those that the [person adds](commands.md#websites-that-the-person-adds) |
| `tags` | For the shelves of the drawer, such as `["travel"]` |
| `news` | What is new in this version. Without it, SalmOS reads the first part of `CHANGES.md`, below the first line that begins with `## ` |
| `data` | What the app [remembers](rules.md) at first: some fields of its model |
| `files` | The text of other files. In a repository you don't need it. The file of `entry` is beside `salmos.json` |

The app gets only what is in its own `app` table **and** in `may`. So a mistake in the code can't give it more.

To publish an update, change `version` and push. Everybody who has the app sees it under
[Updates](drawer.md#updates).

### Which SalmOS it needs

A new SalmOS has new widgets and commands, and an older one can't show an app that uses them. With `needs` in `salmos.json`, people
with an older one read "It needs SalmOS 0.7.0 or newer" instead of an error in Lua, and they can't get or update the app before they update SalmOS.
The version of the app that they have goes on working.

`salmos app new` and the app drawer write the version that you have, because nobody has tried an older one. When you know that your app
works there too, write a lower number. The drawer writes its own number again when it writes the files the next time.

Without `needs`, SalmOS tries the app and shows whatever goes wrong. SalmOS 0.6.0 and older ones don't know this field and do the same.

An app can be [checked by SalmOS](drawer.md#checked-by-salmos). The mark is for the exact `salmos.json` and the file of `entry`, so
every change of them needs a new check. `CHANGES.md` doesn't count.

The repository must be public.

## Addresses

An address is `owner/repo`, then the folder, then `@` and a version:

| Address | What people get |
| :-- | :-- |
| `ana/trips` | The app at the top of the repository, from its main branch |
| `ana/apps/trips` | The app in the folder `trips` of the repository `ana/apps`. A folder in a folder works too |
| `ana/apps/trips@beta` | The same from the branch `beta`. Its updates come from there |
| `ana/apps/trips@trips-1.2` | From a tag. It stays at exactly that version and never has updates |
| `ana/apps/trips@1f3c5d7` | From a commit, with at least 7 letters. It stays there too |
| `ana/apps/trips.salmos` | One file instead of a folder: `.salmos`, `.json` or `.lua` |

The link to the page of a folder on GitHub is an address as well, such as `https://github.com/ana/apps/tree/main/trips`.

- **Two folders are two apps.** Each has its own data, its own updates and its own place in
  [Agora](drawer.md#agora).
- **Two versions of one folder are one app.** When you get another version, it takes the place of the one that you have.
- A branch, a tag or a folder can have letters from `a` to `z`, large or small, digits, `-`, `_` and dots, but not begin with a
  dot. Branches and tags can also have `/`, `+` and `@`. A branch with a `/` has to stand behind the `@`, because in a
  link nobody can tell it from a folder.
- A commit has to be in the main branch, or be the last one of another branch or a tag. GitHub shows the commits of
  [copies of a repository](../how-it-works/decisions.md#an-address-on-github-says-everything) under the name of the
  original, so SalmOS checks this.

`salmos app check ana/apps/trips` checks an app at its address, as others get it.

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
