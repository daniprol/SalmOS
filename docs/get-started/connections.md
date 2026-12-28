# Connect services and programs

With a connection, the agent and your apps can work with your account at another service, or with another program on your computer:

- *Which pull requests wait for me?*
- *When am I free on Thursday?*
- *Make an app that shows my open issues in Linear.*
- *Which of my Workers has errors today?*

Open the **App drawer** and choose **Connections** at the left. Everything that speaks the Model Context Protocol (MCP) can be there. Most
services have such a server, and there are thousands of small programs.

![The connections in the App drawer: those that you have, and well-known ones to add](../images/connections.png)

You don't have to go there first. When a request needs a service that you haven't connected, the answer of the agent has a button for it.

![The agent needs Linear, and has the button Connect Linear below its answer](../images/connect.png){ width="420" }

## Add one

- **A well-known one**, such as Notion, Linear or Sentry: choose it, and press **Connect**.
- **Any other**: write its name in the field at the top and press ++enter++. SalmOS looks in the
  [public list of MCP servers](https://registry.modelcontextprotocol.io). Everybody can publish there, so look at who made it, which stands below the name.
- **From its website**: press **Add your own** and paste what the website shows. That can be an address, a command such as
  `npx -y @modelcontextprotocol/server-filesystem ~/notes`, or the JSON that is meant for another program, also with several servers.
- **In a terminal**: [`salmos mcp add`](../reference/command-line.md#connections) takes the same, and the words of `claude mcp add` too.

### A server with an address

SalmOS connects to it and lists its tools. If it wants you to sign in, your web browser opens its page, and SalmOS goes on when you are
done. If it wants a key, its page has a field for that. The address has to begin with `https://`, except on your own computer or network. When no web browser opens, press **Copy the address** and open it in one on this computer.

A few services let in only programs that they know. Then the page has a field for a *client ID*, which you make at the service.

### A program on your computer

It starts only after you have seen its whole command and pressed **Start it**. From then on SalmOS starts it when the agent or an app needs it,
and ends it after ten minutes without work.

!!! warning "A program has all of your rights"
    It isn't [confined](../how-it-works/permissions.md#shell-commands) like the commands of an agent. It can read your files and use the internet. Start only
    what you would also install.

The program itself has to be there: `npx` comes with [Node.js](https://nodejs.org), and `uvx` with [uv](https://docs.astral.sh/uv/).

## What an added one may do

At the start, the agent can use all of its tools, and SalmOS asks you **each time**. The question shows everything that would be sent.

![The tools of a connection: those that only read, those that can change something, and what one of them may do](../images/tools.png)

On its page you decide for each tool:

| | |
| :-- | :-- |
| **Off** | Nobody can use it |
| **Ask me each time** | As at the start |
| **Run without asking** | The agent uses it at once, and an app [asks once](#one-question-for-an-app). It isn't there for a tool that changes something, as the server says. When the server says nothing about it, look at what the tool does before you choose this |

**Always allow this tool** in the question does the same as the last one, and **Let these run** does it for all tools that only read. SalmOS can't check if that is true, so do it for servers that you trust. When a server changes
such a tool later, your yes ends, and SalmOS asks again.

What can change something always asks, in every [mode](../agents/modes.md), also in YOLO and also after your own click. Undo can't take back what happened at a service.

Four services are different: SalmOS knows GitHub, Google Calendar, Gmail and Cloudflare itself, and [has its own rules for them](#github-google-and-cloudflare).

## GitHub, Google and Cloudflare

### GitHub

1. Make a [fine-grained token](https://github.com/settings/personal-access-tokens/new) at GitHub. Choose only the
   repositories that you need, and give it only the right to read what you need, such as *Contents*, *Issues* and
   *Pull requests*. To let SalmOS write there, choose *Read and write* for these.
2. Paste it on the page and press ++enter++. SalmOS tries it at once.

GitHub decides what the token may do, so what you leave out there can't happen here.

### Google Calendar and Gmail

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

### Cloudflare

1. Make a [token](https://dash.cloudflare.com/profile/api-tokens) at Cloudflare, with **Create Custom Token**. Give it the right
   to *read* Account Settings, Workers Scripts, Workers Observability, D1 and Workers R2 Storage.
2. Paste it on the page and press ++enter++. SalmOS tries it at once.

SalmOS can only read at Cloudflare. It has no tool that changes something there.

To count requests and show logs, Cloudflare wants the right to *edit* Workers Observability, although this only reads. Without it you
still see your Workers, their errors, databases and storage.

### What they may do

For these four, SalmOS has [its own list](https://github.com/daniprol/salmos/tree/main/crates/os-engine/src/services/catalog) of the
tools and of which ones only read. What the server says about them counts for nothing, and a tool that is
not on the list can't be used. Some are left out on purpose, such as filters that forward your mail.

| | At the start | When it is used |
| :-- | :-- | :-- |
| **What it may read** | On | The agent and original apps use it without asking. All other apps ask [once for each service](#one-question-for-an-app) |
| **What it may change** | Off | It asks each time, in every [mode](../agents/modes.md), also in YOLO and also after your own click |

The question before a change shows everything that would be sent. Undo can't take back what happened at a service, and tells you so.

![The question before a comment goes to GitHub, with all of its text](../images/service.png){ width="420" }

## One question for an app

An app that an agent made, or that you got from somebody else, asks once for everything that it reads at a service. The question
has the whole list, in words.

- **Allow in this window** lasts until you close the window.
- **Always allow** is there for an app in your [app drawer](../apps/drawer.md). It lasts until you take it back: select the app in the
  drawer and press **Ask me again about GitHub**, or whatever the service is. The list is there too.

A yes counts only for the list that you saw. SalmOS asks again when an update wants to read something new, when an agent
changed the app, and when something from elsewhere, such as a web page, is in the window. It stays when you enter another key for
the same service, so take it back first if the app shouldn't see the other account. Changing something is never in the list and asks each time.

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
- **Remove** makes SalmOS forget the connection and its key. Undo brings back a connection that you added, but not its key. To make a key useless everywhere, delete it at the service too: at
  [GitHub](https://github.com/settings/personal-access-tokens), [Google](https://myaccount.google.com/connections) or
  [Cloudflare](https://dash.cloudflare.com/profile/api-tokens), for example.
- **A program that lies in the SalmOS folder can't be a connection**, because an agent could change it there.
- Only you, at this computer, can add, change and remove connections. No agent, app or guest can.
