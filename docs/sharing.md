# Share a desktop

Another computer can show your desktop, or work on it with you. SalmOS doesn't send a video. It sends
the widgets as data and then only what changed. The other computer draws them itself, so the picture is
sharp and scrolling is immediate.

For a second computer of your own, there is an [easier way](devices.md) that you set up once.

## Share yours

```bash
salmos --server 0.0.0.0:7070
```

SalmOS prints two links: one for people who may only **watch**, and one for people who may **use** it.
Send one of them to the other person.

## Open one

```bash
salmos --connect 'ws://192.168.1.20:7070/?token=...' --name Ana
```

Use the whole link, in quotes. `--theme win95` changes the theme on your screen only.

## Who may do what

| | Watcher | Guest who uses it |
| :-- | :-- | :-- |
| See all windows, live | Yes | Yes |
| Use apps, move and close windows, undo | No | Yes |
| Open the files in your SalmOS folder | No | Yes. Private ones, such as `.env`, only after *you* allow it |
| Ask your agent | No | Yes, with your model and your key |
| Run a command, or overwrite a file | No | Only after *you* allow it |
| Answer permission questions | No | No |

While SalmOS asks *you* something, your guests see the question without buttons and wait for your answer.

Everybody works in the same windows. What a guest does has their name in the history, and
undo works on it too. A guest can go back in the history, but what somebody else did can always be redone: until
then, or until you go on, the guest can't change anything. Scrolling, open menus and the text cursor
are private to each screen. The taskbar says who else is here and which window they look at, such
as `With Ana (Notes)`.

## Keep it safe

There are two ways to connect. What people see and may do is the same with both.

| | `--server 0.0.0.0:7070` | `--server quic://0.0.0.0:7070` |
| :-- | :-- | :-- |
| Protocol | WebSocket, over TCP | QUIC, over UDP |
| Encrypted | No | Always |
| Works through an SSH tunnel | Yes | No |

### Encrypted, with QUIC

```bash
salmos --server quic://0.0.0.0:7070
```

The other person opens the link in the same way as before. It is longer now, because it ends with the
fingerprint of your certificate:

```bash
salmos --connect 'quic://192.168.1.20:7070/?token=...#cert=...' --name Ana
```

There is nothing to set up. SalmOS makes a new certificate each time you start to share, or keeps one if you
have [devices](devices.md). The other SalmOS connects only to the computer that has it. Send the link in a way that only the other person can
read, such as an encrypted chat.

A firewall must let **UDP** through on that port. SalmOS doesn't open a way through your router: over
the internet, use a VPN, or forward the port yourself.

### With WebSocket

!!! warning "Without `quic://`, the connection is not encrypted"
    It is plain `ws://`. Anybody on the way can read your desktop and the link. Use it only in a network
    that you trust.

An SSH tunnel makes it safe over the internet. Share only with your own computer:

```bash
salmos --server 127.0.0.1:7070
```

On the other computer, open the tunnel and then the link exactly as SalmOS printed it:

```bash
ssh -L 7070:localhost:7070 you@your-computer
salmos --connect 'ws://127.0.0.1:7070/?token=...'
```

### With both

- Whoever has a link can use it. New links are made at every start, and the old ones stop working.
- Up to 16 people can be connected.

## A desktop on a server

Sharing works without a screen too. The program runs until you stop it:

```bash
salmos --headless --server 127.0.0.1:7070
```
