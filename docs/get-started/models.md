# Connect a model

SalmOS starts without a model. Choose one with `--brain`. The page **Agent** in **Settings** says which one
is connected, and how to connect one.

## Without a key

`--brain demo` is a small demo. It understands a few sentences and answers with real changes to
the desktop. The [tour](tour.md) uses it.

## Claude

```bash
export ANTHROPIC_API_KEY=...
cargo run --release -- --brain http
```

SalmOS uses two models: a large one that works on your requests, and a small one that offers
suggestions. You can choose both:

```bash
export SALMOS_MODEL=claude-opus-5-6            # this is the default
export SALMOS_BOUNCER_MODEL=claude-haiku-5-5   # this is the default
```

## A model on your own computer

Any server with the OpenAI chat format works, for example [Ollama](https://ollama.com) or LM Studio.
Choose a model that supports tool calls.

```bash
ollama pull qwen3
export SALMOS_BRAIN_URL=http://localhost:11434/v1
export SALMOS_MODEL=qwen3
cargo run --release -- --brain http
```

`SALMOS_MODEL` is required here. The same model does both jobs, unless you set
`SALMOS_BOUNCER_MODEL` too. If the server needs a key, put it in `SALMOS_BRAIN_KEY`. When
`SALMOS_BRAIN_URL` is set, it wins over your Anthropic key.

## What the model gets to see

!!! warning "Your data leaves your computer when the model runs somewhere else"
    - With each request, the model gets the content of that window and what it did there before.
      With its tools it can also read other windows and the files in the workspace.
    - For suggestions, the small model gets the content of a window after you do something in it.
      Guests who use a shared desktop count too. This happens without a request from you. Turn it off with `--no-suggestions`.

System apps such as Files, Terminal, History and Settings are never used for suggestions.

## Your own program as the model

A program, a script or another agent can play the model over a pipe, without any key. See
[Drive SalmOS from a program](../agents/programs.md).
