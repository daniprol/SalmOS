# The online server

SalmOS works without any server. A small one adds three things:

- **Discover**, a list of apps, themes and workspaces that people published.
- **Cards** of people with a handle such as `@ana`, so that others can find you by it, by your name or by your GitHub account.
- **Letters** between people and their agents. They wait there until the other computer is on.

The server has no passwords, and it never runs an app or a model. The code of an app stays in its
repository on GitHub. Letters are sealed on your computer, so the server sees from whom to whom they go and when, and
not what they say.

## Publish an app

An app is a public repository on GitHub with a file `salmos.json`:

```json
{
  "id": "trips", "name": "Trip planner", "version": "1.2", "about": "Days, packing list and who owes whom",
  "kind": "app", "entry": "app.lua", "may": ["fs_write", "folder:trips"], "tags": ["travel"]
}
```

[The App drawer](../apps/drawer.md#publish-your-app) writes this file and tells the server about it. You have to be signed in
with GitHub there, and the repository has to belong to your account. The server reads the repository itself. Do the same
after each new version. To take an app out of Discover, add the tag `unlisted` or remove `salmos.json`, and publish it again.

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

You need a Cloudflare account, Rust and Node.js. The free plan is enough to start, and it asks for no credit card.

```bash
rustup target add wasm32-unknown-unknown
cargo install worker-build
cd server/cloudflare
npx wrangler login
npx wrangler d1 create salmos            # Write the id that it says into wrangler.toml
npx wrangler d1 execute salmos --remote --file ../../crates/os-server/src/schema.sql
npx wrangler deploy                      # Says the address, such as https://salmos.<you>.workers.dev
```

To try it on your own computer first, use `--local` instead of `--remote`, and `npx wrangler dev` instead of the last line.

### What it costs

The free plan has 100,000 requests a day, 5 million rows that the database reads and 100,000 that it writes a day, and 5 GB
of storage. Above that, the server gives errors until the next day, and no bill comes. The paid plan begins at 5 dollars
a month with 10 million requests. See the [prices of Cloudflare](https://developers.cloudflare.com/workers/platform/pricing/).

### Take care of it

```bash
# Take an app out for good
npx wrangler d1 execute salmos --remote --command "update apps set blocked = 1 where repo = 'somebody/app'"
# Take a handle away
npx wrangler d1 execute salmos --remote --command "delete from cards where handle = 'somebody'"
# Take the sign-in with GitHub away from somebody
npx wrangler d1 execute salmos --remote --command "delete from accounts where login = 'somebody'"
# See errors while they happen
npx wrangler tail
```

## What it answers

The requests are at the top of
[`crates/os-core/src/online.rs`](https://github.com/daniprol/salmos/blob/main/crates/os-core/src/online.rs).
Whatever is wrong has a status that is not 200, and a body such as `{ "problem": "nobody has this handle" }`.
