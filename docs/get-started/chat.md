# Chat on IRC

**SalmIRC** talks to people on IRC, the oldest chat of the internet that is still in use. Open it from the
**SalmOS** menu, or with ++ctrl+shift+i++.

![A channel in SalmIRC, with the networks at the left and the people at the right](../images/chat.png)

IRC belongs to nobody. There are many networks, each with its own channels and people, and you need no account
to talk. Pick a network, write the nick that others see, and press **Connect**.

| Network | What people talk about |
| :-- | :-- |
| Chat Hispano | Everything, in Spanish |
| Libera.Chat | Free software and open projects |
| OFTC | Debian and other free software |
| Rizon | Anime, games and more |
| hackint | Hackers and their clubs |
| Another server | You write its address |

You can use several networks at once. SalmIRC connects again when the window opens, comes back after a break,
and goes to the channels where you were.

## Talk

| To do this | Do that |
| :-- | :-- |
| Find a channel | Press **All channels**, and write a word |
| Go to a channel | Write `/join #name` |
| Write to one person | Double click on their name, or write `/msg name words` |
| Finish a name | Write its first letters and press ++tab++. Another ++tab++ takes the next one |
| Bring back what you wrote | Press ++up++ |
| Answer somebody | Click on their name |
| Copy what was said | Select it with the mouse and press ++ctrl+c++ |
| Not hear somebody any more | Click on their name at the right, and then on **Ignore** |
| See everything that you can write | Write `/help` |

A number beside a channel says how many messages are new, and an `@` that somebody wrote to you.

## Your account

On most networks an account only keeps your nick for you, and a few channels need one. You make it on the page of
the network. Then say **I have an account here** and write your password.

SalmOS keeps the password in the keyring of your computer. No app and no agent can read it, and it goes only to that
network. The connection is encrypted, and a server without a valid certificate gets nothing.

## What stays private

- What you and others write is only in this window. It is not in the [history](../how-it-works/history.md) and
  not in any file, and it is gone when you close the window.
- SalmIRC keeps your networks, your channels, and the nicks that you ignore.
- No code of an agent can change this window.
- Guests on a [desktop that you share](../sharing.md) see it, like all other windows.
- The network sees your messages and usually the address of your computer. Many networks show a part of that address to
  others. A channel is public: anybody in it can keep what you write.

## With the agent

The agent can't read any conversation until you let it, and you do that for each one alone: press the
agent button at the top right. Then it sees the last 100 lines there and what comes after them, and they
go to the company of your model. The same button stops it.

With that, **What did I miss?** tells you what they talked about. You can also ask the agent to answer somebody.
What it tells you stays in the app Agents, like all its answers. What it read doesn't.

- **It asks you before every message**, in each of its [modes](../agents/modes.md), and the question shows the exact words.
- **Its messages begin with `[AI]`**, so that nobody takes them for yours.
- **It does nothing else there.** It can't join, leave, change your nick or see your other conversations.
- What others write is [not from you](../agents/modes.md), so it can't give orders to the agent without a question to you.

!!! warning "The people there did not agree to it"
    Networks have rules for this, and so do channels. [Libera.Chat](https://libera.chat/policies/) allows a model
    to read a channel only when its operators have agreed and everybody there was told. Ask first.

## What it can't do

- **Send files** or receive them, because that would show your address to the other person.
- **Show pictures.** An address opens in Browser when you click on it.
- **Stay online** while SalmOS is closed. Some servers have the last messages for you when you come back.
