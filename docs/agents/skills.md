# Skills

A skill tells your agent how you want something done, so that you explain it only once: how your weekly report looks, how you name
invoices, what to check before a release. It is a folder with a file `SKILL.md`, in the
[open format](https://agentskills.io) that other agents use too. So a skill that you have for one of them works here, and yours work there.

![The shelf Skills in the app drawer: your skills, and at the right what one of them is for, what is in it, and two check marks](../images/skills.png)

## Use one

- **Just ask.** With each request, your agent sees the names of your skills and what each is for. When one fits, it reads it and follows it.
- **Or name it.** Type `/` in the [agent box](overview.md#ask) and choose one, such as `/weekly-report for May`. The agent then begins with it.
- **Or press Use it** in the app drawer, on the shelf **Skills**.

The agent box says which skill it used. To keep one for the times when you name it, clear the box **Your agent uses it when it fits**.

SalmOS comes with two: **Make a skill**, and **Weekly review**, which reads your to-do list and your notes and writes `reviews/<date>.md`, in the same form each
week. You can switch them off.

## Get one

Open the **App drawer** and choose **Skills** at the left, then **Add a skill**.

- **Let the agent write it.** Say what you do again and again, and it asks what it needs to know. When it has just done something that you
  will need again, press **Make a skill** below its answer. It writes the skill into the folder `skills` in your SalmOS folder, where the
  drawer finds it. You read it and add it. The agent can't do that itself.
- **Add a folder**, or a `.zip` or `.skill` file. The drawer also shows the skills that other agents have on this computer, in
  `~/.claude/skills` and `~/.agents/skills`. The folder is copied and stays as it is.
- **From Agora**, where people publish what they made. **Look around** opens its page **Skills**. You read all of a skill there before you get it, and
  see whether SalmOS [checked](../apps/drawer.md#checked-by-salmos) exactly these files.
- **From GitHub.** Write the [address](../apps/packages.md#addresses) of its folder into the field at the top, such as `ana/skills/weekly-report`.
- **In the terminal**, with [`salmos skill add`](../reference/command-line.md#skills). A SalmOS that is open sees it at once.

Before you add one, you see all that is in it: the text that your agent would read, the other files, and its scripts. Your own agent can
[review it](../apps/drawer.md#a-review-by-your-agent) first.

![A skill before it is added: what is in it, what it needs, and what it tells the agent](../images/skill-read.png)

## What a skill can't do

**It gives your agent no rights.** A skill is only words. Whatever it says, your agent still asks where it has to, and the lines in
a `SKILL.md` that want to allow some tools without a question, such as `allowed-tools`, do nothing here.

**The words of somebody else stay theirs.** When your agent reads a skill that isn't yours, that counts like
[reading a web page](modes.md#when-it-asks-in-every-mode): before it then changes something, it asks you, in every mode. The question says which skill it is
and whose. If you have read the
skill and trust it, set the box **I have read it, and it counts like my own words**. That is for exactly these files. An update takes it back.

**Its scripts are commands like any other.** They run only after your yes, and stay [confined to your folder](../how-it-works/permissions.md#shell-commands).

## Change, update, remove

- The pencil opens the text. A skill from somebody else that you change gets no more updates, and still counts as theirs.
- A skill from GitHub or a link has [updates](../apps/drawer.md#updates), like an app. You see each line that is different before you take one.
- ++ctrl+z++ takes back all of it: adding, changing, updating, removing.

## Write one yourself

```markdown
---
name: weekly-report
description: Writes the report of the week from my notes. Use it when I ask for a weekly report or a summary of the week.
---
1. Read the notes in `notes/` of the last seven days.
2. Write three lists: done, next, and what waits for somebody else.
3. Save it as `reports/<date>.md`, with one sentence at the top that says how the week was.
```

- **The description decides when it is used**, because it is all that an agent sees at first. Say what the skill does and when to use it.
- Put the description in quotes when it has a colon. SalmOS understands it without them, and other programs don't.
- The rest is for later, so it can be longer. Put large parts into files of their own, such as `references/template.md`, and say when to read them.
- Write only what an agent wouldn't do right by itself, and never a password.

`salmos skill new weekly-report` makes such a folder, `salmos skill check` looks if it is right, and `salmos skill add` adds it. **Share it** in
the drawer writes the folder of a skill to `skills/<name>` in your SalmOS folder. In a public repository, others can add it by its address.

## Publish it in Agora

Choose the skill in the drawer and press **Publish…**. It is like [publishing an app](../apps/drawer.md#publish-your-app): **Write its files** puts
the folder into `skills/<name>`, you put it into a public repository of yours, and SalmOS looks if all of the files are the same there before it
tells the server. What others see on its card is the first sentence of its description. To take it out again, remove its `SKILL.md` from the
repository, press **Check the repository**, and then **Take it out of Agora**.

A skill can have up to 200 files and 4 MB. Yours are in `.salmos/skills`, or in `skills` beside your
[other data](../reference/command-line.md#the-desktop), one folder for each. Apps and agents can't change this folder. You can.
