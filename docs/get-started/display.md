# Screen, scale and sizes

SalmOS fits 720p, 1080p, 1440p and 4K screens, and those between and above. Everything is drawn for the real
pixels of the screen, so letters and icons are sharp at every size.

Open **Settings**, **Display** to change how large things are.

![The Display page of the settings](../images/display.png)

## Scale

The scale makes the whole desktop larger or smaller. With **Automatic**, SalmOS takes what the computer says. On Linux
many computers say nothing, and then it follows from the height of the screen:

| Screen | Scale | As much room as |
| :-- | :-- | :-- |
| 1280×720 | 100% | 1280×720 |
| 1920×1080 | 100% | 1920×1080 |
| 2560×1440 | 125% | 2048×1152 |
| 3840×2160 (4K) | 200% | 1920×1080 |

You can choose from 100% to 400%, as far as the desktop still has room for 960×600. A window of SalmOS that is too
small for the new scale grows.

++ctrl+plus++ makes everything larger, ++ctrl+minus++ makes it smaller, and ++ctrl+0++ goes back to what suits the
screen. You can [change these keys](keys.md) too.

## Sizes

The sizes change one kind of thing, and whatever holds it makes room:

| Size | What it changes |
| :-- | :-- |
| Text | The letters in windows, menus and the taskbar |
| Terminal and code | The letters of the terminal, and of changes in files |
| Small icons | Those in lists, menus and buttons |
| Desktop icons | Those on the desktop and in the dock |
| Buttons and rows | Buttons, fields, rows, titles and scroll bars |
| Space between things | |
| Taskbar | Its height |

**Compact**, **Usual** and **Large** change all of them at once. They work in all ten [themes](../themes/gallery.md) and
in your own ones. Windows that still have their first size grow with the text. Those that you resized stay as they are.

## Ask the agent

Press ++ctrl+k++ and write `I can hardly read this`. The agent can propose a scale and sizes. You see what it wants to
change, and nothing happens without your yes. It can't change any other setting.

## On another computer

The scale and the sizes belong to your desktop. Whoever [looks at it from another computer](../sharing.md) sees your
sizes, but has a scale of their own: with the same keys, or with `--scale`.
