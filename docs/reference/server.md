# The online server

SalmOS works without any server. A small one adds three things:

- **Agora**, a list of apps, skills, themes and workspaces that people published.
- **Cards** of people with a handle such as `@ana`, so that others can find you by it, by your name or by your GitHub account.
- **Letters** between people and their agents. They wait there until the other computer is on.

It also has a small **website**, where everybody can see what SalmOS is and look around in Agora.

The public one is at <https://salmos.daniprol.workers.dev>, and SalmOS uses it from the start. In **People**, on the page
**You**, **Another server** lets you use one of your own, or none.

The server has no passwords, and it never runs an app or a model. The code of an app stays in its
repository on GitHub. Letters are sealed on your computer, so the server sees from whom to whom they go and when, and
not what they say.

## Publish an app

An app is a public repository on GitHub, or a folder in one, with a file `salmos.json`:

```json
{
  "id": "trips", "name": "Trip planner", "version": "1.2", "about": "Days, packing list and who owes whom",
  "kind": "app", "entry": "app.lua", "may": ["fs_write", "folder:trips"], "tags": ["travel"]
}
```

[The App drawer](../apps/drawer.md#publish-your-app) writes this file and tells the server about it. You have to be signed in
with GitHub there, and the repository has to belong to your account. The server reads the repository itself. Do the same
after each new version. To take an app out of Agora, add the tag `unlisted` or remove `salmos.json`, and publish it again.

Its [address](../apps/packages.md#addresses) can have a folder and a version. Each folder is an app of its own, whatever its
version, so publishing `ana/apps/trips@v2` replaces `ana/apps/trips@v1`. A wrong branch or tag is an error, and
changes nothing.

A [skill](../agents/skills.md#publish-it-in-agora) is a folder with a `SKILL.md` and no `salmos.json`. Its name, its description and its version, if it has one, come from the
top of that file. SalmOS also sends the names of its other files, up to 40, because the server can't ask GitHub what is in a folder without
an account there. The server reads each of them, and refuses a skill with a file that isn't there.

### Checked by SalmOS

Some versions have the mark [Checked by SalmOS](../apps/drawer.md#checked-by-salmos). One account on GitHub can give it and take it
back: the number `CHECKER` in `crates/os-server/src/checks.rs`. For a server of your own, write the number of your account there, which
is the `id` at `https://api.github.com/users/<name>`.

When you are signed in with that account, the page of every app from a repository has the button **Mark as checked**, also when the app
isn't in Agora. The server keeps a hash of its two files, or of all files of a skill, and the date, and gives the whole list to everybody who asks.

### How the website shows it

The website has a page for each app, such as `/agora/ana/apps/trips`, and one for each author, such as `/agora/ana`. The addresses from before the
name Agora, which began with `/apps` and `/makers`, lead there too.

- **Categories** come from the tags. `travel`, `home`, `work`, `learning`, `money` and `games` have a place on the first page.
  Skills, themes and workspaces are there without a tag. An app is in the most used ones by the number of people who use it.
- **A picture** is optional. Put a `picture.png` beside `salmos.json`, about 1600 × 1000, and it takes the place of the
  icon on the page of your app. It is the one of the commit that you published.

## Run one on your own computer

```bash
cargo run --release -p os-server -- --address 127.0.0.1:8787 --data salmos-server.db
```

SalmOS talks only to servers with https, or to one on the same computer. For others, put it behind a web server that has a
certificate.

## Let people sign in with GitHub

This works without any setup, with the OAuth app that SalmOS has at GitHub. There is no secret, and nothing to keep safe.
For a server under another name, you can make an app of your own, which is free:

1. Open [New OAuth app](https://github.com/settings/applications/new) in the settings of your GitHub account.
2. Write `SalmOS` as the name, and `https://github.com/daniprol/salmos` as the homepage and as the callback URL. SalmOS
   doesn't use the callback, but GitHub wants one.
3. Switch on **Enable Device Flow**, and press **Register application**.
4. Put the **Client ID** that you see into `GITHUB_APP` in `crates/os-server/src/github.rs`, and build the server again.

GitHub allows 50 sign-ins an hour for each such app.

## Put one on Cloudflare

You need a Cloudflare account, Rust, Node.js and `jq`. The free plan is enough to start, and it asks for no credit card.

```bash
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.10.0 --locked
cd server/cloudflare
npm ci
npx wrangler login
./deploy.sh preview      # A server to try things on. The last line is its address
./deploy.sh real         # The real one, such as https://salmos.<you>.workers.dev
```

Do the same after each change. `deploy.sh` makes the database the first time, in western Europe, and later it only adds what is new.

To try it on your own computer first:

```bash
npx wrangler d1 migrations apply DB --local --env ""
npx wrangler dev --env ""
```

### From GitHub, by itself

[`server.yml`](https://github.com/daniprol/salmos/blob/main/.github/workflows/server.yml) does this whenever the server
changes in `main`. It puts the preview online, uses it like two people would, and goes on to the real server only if that
worked. In a repository of your own, it needs an environment called `cloudflare`:

1. Allow only the branch `main` in it.
2. Add the secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. The token may do three things: **Workers: Admin**,
   **D1: Edit** and **Account Settings: Read**.

Without them, it does nothing.

### Change the tables

Add a file such as `0003_colors.sql` in `crates/os-server/src/tables`, and its name to `TABLES` in `lib.rs`. Never change a
file that is there, because servers have run it. The tables change shortly before the program does, so add things, and take
something away only when no server uses it any more.

### What it costs

The free plan has 100,000 requests a day, 5 million rows that the database reads and 100,000 that it writes a day, and 5 GB
of storage. Above that, the server gives errors until the next day, and no bill comes. The paid plan begins at 5 dollars
a month with 10 million requests. See the [prices of Cloudflare](https://developers.cloudflare.com/workers/platform/pricing/).

### Take care of it

```bash
# Take an app out for good. Its name is the address in small letters, without a version
npx wrangler d1 execute DB --env "" --remote --command "update apps set blocked = 1 where repo = 'somebody/apps/trips'"
# Take a handle away
npx wrangler d1 execute DB --env "" --remote --command "delete from cards where handle = 'somebody'"
# Take the sign-in with GitHub away from somebody
npx wrangler d1 execute DB --env "" --remote --command "delete from accounts where login = 'somebody'"
# See errors while they happen
npx wrangler tail --env ""
# Go back to the version before. The tables stay as they are
npx wrangler rollback --env ""
```

## Change the website

The pages are templates in `crates/os-server/templates`, and their data comes from `src/site.rs`. Styles, pictures and the one
script are in `crates/os-server/site/static`. A new file there also needs a line in `src/site/files.rs`. Each page works
without the script, which only adds the film, results while you type, and the buttons that copy.

The film on the first page is SalmOS 0.4.0. The desktop and the agents of the three friends were answered by Claude models, in
one run with four copies of SalmOS on one computer, which wrote to each other through a server. The program was then filmed
with those answers, without the first try of the app, which had an error that SalmOS reported and the model repaired. The people and their files are made up. The booking site is a small test page
that ran on the same computer: the agent filled in its form and sent it after a yes, but no real service was asked, and no
house was booked. The page says this below the film.

## What it answers

The requests are at the top of
[`crates/os-core/src/online.rs`](https://github.com/daniprol/salmos/blob/main/crates/os-core/src/online.rs).
Whatever is wrong has a status that is not 200, and a body such as `{ "problem": "nobody has this handle" }`.
