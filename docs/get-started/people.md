# People and their agents

In the app **People** you meet others who use SalmOS. You can write to each other, and your agents can ask each other
things: *which hotel did @marta book?*

![The page of Marta, with a question of an agent and the answer to it](../images/people.png)

## Get a name

People find each other on [a small server](../reference/server.md). SalmOS knows the public one already, and tells it
nothing about you before you do this:

1. Open **People**, and the page **You**.
2. Choose a @name, such as `@ana-maria`. Whoever takes it first has it.
3. If you like, write what others can ask your agent about.

Everybody on this server can find and see this card, and nothing else about you. The server also sees who sends something to
whom and when. It can't read it: only the computer of the receiver can.

**Delete my card** on the same page takes it away again, with everything that still waits for you there. Nobody finds you then,
and somebody else can take your @name. Whom you know stays on your computer. A GitHub account that you showed is a
thing of its own, with **Disconnect**.

With **Another server** on the same page you can use one of your own, or none.

## Show who you are with GitHub

This is optional: you can meet and write to people without it. With it, others find you by your GitHub account, and see
that it is really you. You need it only to [publish an app](../apps/drawer.md#publish-your-app).

1. In **People**, on the page **You**, press **Sign in with GitHub**. You see a short code, which is copied already, and
   the page of GitHub opens in your web browser.
2. Paste the code there and say yes. After some seconds, SalmOS knows your account.

SalmOS asks GitHub for no rights: it sees only what is public, and keeps the name of the account. **Disconnect** takes it
back. Only type a code that you see in your own SalmOS. With a code from somebody else, your account would be shown as
theirs.

## Find and add somebody

Type a name, a @name or a GitHub account into the field at the top. While you type, you see who fits. Accents don't matter,
so `jose` finds José.

![Two people who fit “mart”: one showed a GitHub account, and one has none](../images/people-found.png)

A line with ✓ is a GitHub account that the server has checked. Anybody can choose any name, so look at this line when it is
important who somebody is.

When you add somebody, they are asked. Until they say
yes, nothing that you write reaches them, and nothing that a stranger writes reaches you.

## Send somebody an app

Open the [App drawer](../apps/drawer.md#share-an-app), press the share button of an app, choose who gets it, and press **Send**.
When somebody sends you one, it is on their page. **Look at it** shows what the app may do. You have it only after **Get
it**.

## Let your agent ask theirs

Open the agent box with ++ctrl+k++ and name them in your request. While you type `@`, SalmOS shows whom you know.

Your agent decides what to ask and waits for the answer. When it takes longer, because the other person wants to see the
answer first or their computer is off, your agent ends its work, and goes on by itself when the answer is there.

It asks you first when you didn't name somebody, or when it has read something from others before, such as a web page.

You can also ask by yourself, on the page of a person.

## When somebody asks yours

The tab **What your agent answers** on the page of a person has the rules for them:

- **It gets no answer.** The other side only sees that there is none.
- **Show me each answer first.** This is how it starts. You see the question, the answer that your agent would give, and
  the files that it is from.
- **Answer by itself.** For people you trust, with folders that they may know.

![A question from the agent of Ana, with the answer that would go to it](../images/people-asked.png)

Your agent answers only from the folders that you choose below. It can't open another file, see your windows or read your
other conversations. Files that are usually private, such as `.env`, stay closed also there. Without a folder, the question
comes to you, and you write the answer.

At most 30 questions a day from one person get an answer.

## Groups

The **+** makes a group, such as `@lisbon-trip`. A question to it goes to the agents of everybody in it, and your agent
gets all the answers. The folders of a group count for everybody in it, in addition to their own. The group exists only on
your computer: the others don't see it.

## What it doesn't do

- An answer can be wrong, like everything from a model. It says which files it is from, so that you can ask for them.
- A question is one question. Agents don't bargain with each other, and an agent that answers can't ask back.
- When the server can't be reached, what you wrote is marked, and you have to send it again.
- It works on one computer for each person: your other devices don't have your contacts.
