# Read and write mail

**Mail** shows the letters of all your accounts in one window. Open it from the **SalmOS** menu, or with
++ctrl+shift+m++.

![The inbox of Mail, with a conversation open at the right](../images/mail.png)

It works with every mailbox that speaks IMAP and SMTP, which nearly all do. The letters stay on your server, and
SalmOS keeps a copy on this computer. So lists, letters and searches are there at once, also without a network.

## Connect your mailbox

Write your name and your address. For the usual providers SalmOS knows the servers, for others it asks the
provider, and if nobody knows them you write them yourself. Then type your password, and press **Connect** or ++enter++.

| Your mailbox | What you need |
| :-- | :-- |
| Gmail, iCloud, Yahoo, AOL, Fastmail | A password that is only for SalmOS. The window has the page where you make it |
| Outlook, Hotmail, Microsoft 365 | A free id that you make at Microsoft once. See below |
| Proton | [Proton Mail Bridge](https://proton.me/mail/bridge) on this computer, and the password that it shows |
| Another one | Usually your normal password |

??? note "Outlook and Microsoft 365"
    Microsoft lets no program in with a password, only programs that are registered there. SalmOS is not, so you
    register your own copy:

    1. Open [entra.microsoft.com](https://entra.microsoft.com) and go to **App registrations**, **New registration**.
    2. Choose accounts in any directory and personal Microsoft accounts.
    3. As the platform take **Mobile and desktop applications**, with the address `http://localhost`.
    4. Copy the **Application (client) ID** into Mail.

    Then you sign in on Microsoft's own page, in your web browser. A company can forbid this for its mailboxes.

SalmOS keeps the password in the keyring of your computer. No app and no agent can read it, and it goes only to
your mail server. The connection is encrypted, and a server without a valid certificate gets nothing.

## Go through your letters

Each row can have a dotted button with the next step: copy the code to sign in, open the ticket or the invoice, or
answer the invitation, or write a reminder. ++tab++ does it. Mail finds these on this computer, without a model.

| To do this | Press |
| :-- | :-- |
| Next or previous conversation | ++j++, ++k++ |
| Archive | ++e++ |
| Move to the trash | ++hash++ |
| Snooze until tomorrow morning | ++h++ |
| Star, or mark as unread | ++s++, ++u++ |
| Choose several | ++x++ |
| Undo | ++z++ |
| Reply, reply to all, forward | ++r++, ++a++, ++f++ |
| See what you can do with a conversation | Right click |
| Write a letter, and send it | ++c++, ++ctrl+enter++ |
| Search | ++slash++ |
| Show all keys | ++question++ |

A search finds words in all letters while you type. Of letters that are older than a year it knows only who wrote,
when and about what, unless you choose more under **…**, **Accounts**. You can also say more:
`from:ana has:file before:2026-10 "last week"`. The button beside the search keeps it at the left.

## Write

A letter is saved while you write. After **Send** you have ten seconds to take it back, and **Later** sends it at a
time that you choose, while SalmOS runs. If you write about a file and there is none, Mail tells you before it sends. If a
server doesn't take a letter, it goes back to **Drafts** with the reason.

### If nobody answers

Do you need an answer? Choose a day under **If nobody answers**, beside **Send**. When somebody answers before that day, nothing happens. Otherwise your
letter is on top of your inbox again. Open it, and a short reminder is ready beside it: press **Send**, or change it first. SalmOS never sends one
on its own.

- An automatic answer, such as that somebody is on holiday, doesn't count.
- Until that day the letter is under **Snoozed**, and it says there when it comes back. **Don't bring it back** below the letter ends the wait.
- SalmOS first looks for new mail, so a letter doesn't come back while there is no network.

## See who really wrote

- **Mail reads letters as text.** Nothing comes from the network, so the sender doesn't learn that you opened one. The
  button with the picture shows a letter as it was designed, and there you can also load its pictures.
- **A warning stands above a letter** when the sender uses another name than their address, when your server says that it
  is not from where it claims, or when an answer would go to somebody else.
- **A link that says one address and leads to another** asks you first.

## With the agent

Ask the agent about your mail with ++ctrl+k++, for example *What did Pedro want to know?* or *Say yes to Ana*. It can
search, read, and write drafts. What it reads goes to the company of your model.

- **It never sends anything**, in none of its [modes](../agents/modes.md). It writes a draft, and you read and send it.
- **It can choose the day** when a letter comes back if nobody answers. You see the day beside **Send**.
- **What it changes has [marks](../agents/marks.md)**, also a new address among those who get the letter.
- **It asks before it moves letters** or puts a file into one, and the question names them.
- What others write is [not from you](../agents/modes.md), so a letter can't give orders to the agent without a question to you.

A conversation can also be a part of [one window for a goal](../agents/one-window.md#letters-in-it), beside the contract or the plan that it is about.

**Suggest the next step for new mail**, in the menu **…**, is off until you turn it on. Then your small model reads each
new letter and may suggest to reply, archive or snooze. That costs a little for each letter, and it stops at your
[limit](models.md).

## What stays private

- What is in your letters is not in the [history](../how-it-works/history.md), and no code of an agent can change this
  window.
- The copy of your letters is a file that only your user account can read, `salmos.mail.db`. **It is not encrypted.** Encrypt
  your disk if others can get at it.
- Guests on a [desktop that you share](../sharing.md) see this window, like all others.

## What it can't do

- **Read encrypted letters** (PGP and S/MIME), or check their signatures.
- **Keep drafts on the server.** They are only on this computer.
- **Get letters while SalmOS is closed.** Snoozed letters come back, and later ones leave, when it runs again.
- **Keep a calendar.** Your answer to an invitation goes to the organizer, but you write the date down yourself.
