# Why SalmOS

*Five minutes, for everybody. You don't need to know how to program.*

AI agents have learned to use computers. But the computers that we have were made for eyes and hands. SalmOS is an
attempt to build a desktop from the start for both: people, and the agents that help them.

## What is wrong with the desktop that we have

**It hides what it means.** A program on your desktop draws a picture. You see at once that a small square with a check mark
is a finished task. An agent sees dots. So it takes a screenshot, guesses what is on it, moves the mouse to a place, and
takes the next screenshot to find out if that worked. This is slow and expensive, and a window that moved is enough to make it
press the wrong thing.

**It has no memory of who did what.** Each program has an undo of its own, and most things that happen between programs
have none. That is fine while every click is yours. It is not fine when somebody else works on your computer too, and
sometimes gets it wrong.

**It can't be changed.** You can tell an agent "I would like to see the number of words here", and it can write that program in a
minute. But not into the program that you have open. It makes something new, apart from everything else that you use.

Agents in a chat window avoid all of this, and lose something else: you no longer see what they do. You get a text
about it.

## What SalmOS does instead

In SalmOS, a program never draws. It *describes* its window: here is a list, here is a checkbox with the name "Buy milk",
here is a button. This description is the window. Everybody gets the same one.

<div class="diagram">
--8<-- "docs/diagrams/pixels.svg"
</div>

This is the whole trick. It sounds small, and nearly everything else follows from it:

- **You and an agent use the same thing.** A checkbox that you can press, an agent can press, with the same effect. It needs no
  screenshot, and nobody has to build a second door for it.
- **You see what it does.** It works in your windows, in front of you, and not somewhere behind a chat.
- **Programs can change while you use them.** What a window shows is made by a few lines of code, and that code is data
  too. An agent can rewrite it while the window stays open, with everything that you typed.
- **What it changes can be taken back.** One history has the changes on the whole desktop, yours and those of the agents.
- **It asks before it matters.** All that a program or an agent wants from your computer goes through one gate, and what could do
  harm waits there for your answer.
- **It travels well.** Another computer doesn't get a video of your window, but the description. It draws it itself, in its
  own style.

## An example

You write in Notes and wonder how long the text is. You press ++ctrl+k++ and type *add a word count*.

1. The agent gets the description of this window, a few lines long, and your sentence.
2. It answers with a small piece of code: *do what you did before, and put the number of words below*.
3. SalmOS runs this code in a closed box, looks if it works, and uses it. The number is there, and your text is as it
   was.
4. From now on it counts with every letter, without an agent and without cost.
5. If you don't like it, ++ctrl+z++ takes it back.

Try it without any account: start SalmOS with `salmos --brain demo`, which has a small stand-in for an agent that knows
this sentence.

The number of words is a toy, of course. The same five steps also make a column "who paid" in a list of costs, or a
board out of a list of tasks. And when you ask for a whole program, an agent [builds and tests it](../apps/builds.md)
in the background, until you try it and decide.

## What SalmOS is not

- **Not a replacement for your computer.** It is a program that opens in a window, beside everything that you have.
- **Not a chat with tools.** There is a place to talk to the agent, but the work happens in windows.
- **Not a remote control for the programs that you have.** An agent in SalmOS doesn't use your Word or your games. The web, your
  mail, the terminal and your files are there, as windows of SalmOS.
- **Not a company's cloud.** Your files, your history and your keys stay on your computer. You choose who gives you the
  model, also one that runs at home.
- **Not finished.** It is a young program, made to find out if this is the right idea. [What it can't do yet](limits.md) is
  written down as well.

## Go on reading

| If you want to know | Read |
| :-- | :-- |
| What the thoughts behind it are, and what each of them costs | [The ideas](ideas.md) |
| What it is made of, and what happens where | [The big picture](overview.md) |
| Why it was built in this way and not another | [The decisions](decisions.md) |
| What it feels like | [A five minute tour](../get-started/tour.md) |
