# Connect GitHub, Google and Cloudflare

With a connection, the agent and your apps can work with your account at another service:

- *Which pull requests wait for me?*
- *When am I free on Thursday?*
- *Make an app that shows my open issues.*
- *Which of my Workers has errors today?*

Open **Settings**, page **Connections**. SalmOS talks to the official servers of GitHub, Google and
Cloudflare with the Model Context Protocol (MCP).

![The page Connections in Settings, with GitHub connected](../images/connections.png){ width="560" }

## GitHub

1. Make a [fine-grained token](https://github.com/settings/personal-access-tokens/new) at GitHub. Choose only the
   repositories that you need, and give it only the right to read what you need, such as *Contents*, *Issues* and
   *Pull requests*. To let SalmOS write there, choose *Read and write* for these.
2. Paste it on the page and press ++enter++. SalmOS tries it at once.

GitHub decides what the token may do, so what you leave out there can't happen here.

## Google Calendar and Gmail

Google lets nobody in without an *OAuth client*. SalmOS has none that everybody could share, so you make one of
your own. You need it only once, for both services.

1. Follow the quick setup, *Personal mode*, in
   [Google's guide](https://developers.google.com/workspace/guides/configure-mcp-servers). It turns on what the two
   services need. Choose **Desktop app** as the kind of client.
2. Download its JSON file, copy all of its text, and paste it on the page. You can also paste the client ID and
   the client secret with a space between them.
3. Press **Sign in**. Your web browser opens, and Google asks you what SalmOS may do.

Google asks only for what is switched on. After you switch on more, press **Sign in again**. While the client is in
Google's state *Testing*, a sign-in lasts for seven days.

## Cloudflare

1. Make a [token](https://dash.cloudflare.com/profile/api-tokens) at Cloudflare, with **Create Custom Token**. Give it the right
   to *read* Account Settings, Workers Scripts, Workers Observability, D1 and Workers R2 Storage.
2. Paste it on the page and press ++enter++. SalmOS tries it at once.

SalmOS can only read at Cloudflare. It has no tool that changes something there.

To count requests and show logs, Cloudflare wants the right to *edit* Workers Observability, although this only reads. Without it you
still see your Workers, their errors, databases and storage.

## What it may do

Each tool has a switch of its own.

| | At the start | When it is used |
| :-- | :-- | :-- |
| **What it may read** | On | The agent and original apps use it without asking. All other apps ask [once for each service](#one-question-for-an-app) |
| **What it may change** | Off | It asks each time, in every [mode](../agents/modes.md), also in YOLO and also after your own click |

The question before a change shows everything that would be sent. Undo can't take back what happened at a service, and tells you so.

![The question before a comment goes to GitHub, with all of its text](../images/service.png){ width="420" }

### One question for an app

An app that an agent made, or that you got from somebody else, asks once for everything that it reads at a service. The question
has the whole list, in words.

- **Allow in this window** lasts until you close the window.
- **Always allow** is there for an app in your [app drawer](../apps/drawer.md). It lasts until you take it back: select the app in the
  drawer and press **Ask me again about GitHub**, or whatever the service is. The list is there too.

A yes counts only for the list that you saw. SalmOS asks again when an update wants to read something new, when an agent
changed the app, and when something from elsewhere, such as a web page, is in the window. It stays when you enter another key for
the same service, so take it back first if the app shouldn't see the other account. Changing something is never in the list and asks each time.

SalmOS has [its own list](https://github.com/daniprol/salmos/tree/main/crates/os-engine/src/services/catalog) of the
tools and of which ones only read. What a server says about its tools counts for nothing, and a tool that is
not on the list can't be used. Some are left out on purpose, such as filters that forward your mail.

## What you should know

- **What the agent reads goes to your model's provider**, like everything else that it reads. That includes your
  mails, private repositories, and the logs of your Workers with what visitors sent.
- **Others write issues, mails and invitations**, and can put orders for the agent in them. So an answer of a service
  counts as [not from you](../agents/modes.md#when-it-asks-in-every-mode): after it, the agent asks before it changes a
  file, sends something, or reads at *another* service. It can go on reading at the same one.
- **Look at apps from others before you add them.** The drawer shows the tools that an app lists when you add it, but a
  sly app may read more there than you think. What it changes still asks you each time.
- **Your key** is kept [like the key for your model](models.md#where-your-key-is-kept). No window, no app, no agent and
  no recording gets it.
- **Remove** and **Sign out** make SalmOS forget the key. To make it useless everywhere, delete it at
  [GitHub](https://github.com/settings/personal-access-tokens), [Google](https://myaccount.google.com/connections) or
  [Cloudflare](https://dash.cloudflare.com/profile/api-tokens) too.
- This page is there when you choose the agent in Settings, not when you start SalmOS with `--brain`.
