# Share a desktop

Another computer can show your desktop, or work on it with you. SalmOS doesn't send a video. It sends
the widgets as data and then only what changed. The other computer draws them itself, so the picture is
sharp and scrolling is immediate.

## Share yours

```bash
cargo run --release -- --server 0.0.0.0:7070
```

SalmOS prints two links: one for people who may only **watch**, and one for people who may **use** it.
Send one of them to the other person.

## Open one

```bash
cargo run --release -- --connect 'ws://192.168.1.20:7070/?token=...' --name Ana
```

Use the whole link, in quotes. `--theme win95` changes the theme on your screen only.

## Who may do what

| | Watcher | Guest who uses it |
| :-- | :-- | :-- |
| See all windows, live | Yes | Yes |
| Use apps, move and close windows, undo | No | Yes |
| Ask your agent | No | Yes, with your model and your key |
| Run a command, or overwrite a file | No | Only after *you* allow it |
| Answer permission questions | No | No |

While SalmOS asks *you* something, your guests see the question without buttons and wait for your answer.

Everybody works in the same windows. What a guest does has their name in the history, such as
*Notes: typed in body (Ana)*, and undo works on it too. Scrolling, open menus and the text cursor
are private to each screen. The menu bar says who else is here and which window they look at, such
as `With Ana (Notes)`.

## Keep it safe

!!! warning "The connection is not encrypted"
    It is plain `ws://`. Anybody on the way can read your desktop and the link. Use it only in a network
    that you trust.

Over the internet, use an SSH tunnel. Share only with your own computer:

```bash
salmos --server 127.0.0.1:7070
```

On the other computer, open the tunnel and then the link exactly as SalmOS printed it:

```bash
ssh -L 7070:localhost:7070 you@your-computer
salmos --connect 'ws://127.0.0.1:7070/?token=...'
```

- Whoever has a link can use it. New links are made at every start, and the old ones stop working.
- Up to 16 people can be connected.

## A desktop on a server

Sharing works without a screen too. The program runs until you stop it:

```bash
salmos --headless --server 127.0.0.1:7070
```
