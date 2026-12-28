Get it with `salmos update`, or install it with the command in the
[README](https://github.com/daniprol/salmos#quick-start). Your files, open windows and settings stay.

This version brings apps for real work: documents, tables and programs, on the files that you have.

**If you share with somebody, or use several computers, update all of them.** Version 0.4.0 can't show the new apps of another computer, and only says
that the connection is closed. Messages between people go on working.

## New apps

- **[Write](https://daniprol.github.io/SalmOS/get-started/write/)** for documents, as Markdown or Word files. With styles, lists, tables, pictures, PDF, and
  spelling in seven languages.
- **[Sheets](https://daniprol.github.io/SalmOS/get-started/sheets/)** for tables, as CSV or Excel files. With about 500 functions, sorting, charts and
  comments.
- **[Code](https://daniprol.github.io/SalmOS/get-started/code/)** for programs and other texts, with folders, tabs, colors, and find and replace in all files.

Write and Sheets change only the places of a Word or Excel file that you changed. What they can't show, such as a pivot table or a footnote, stays in the
file. When something can't be saved without a loss, they say so and leave your file as it was.

An agent works in the same open file while you type, and you can go through what it did on a copy, line by line.

## More apps to get

Open the App drawer and paste one of these addresses. You see what an app may do before you get it.

- `daniprol/salmos-apps/dataquery` asks large CSV, Parquet and SQLite files, in SQL or through your agent.
- `daniprol/salmos-apps/feeds` reads the news and blogs that you choose.
- `daniprol/salmos-apps/pulse` is a focus timer that tells you when to rest.
- `daniprol/salmos-apps/cloud-status` shows your Cloudflare Workers, their errors, databases and storage.

## Also new

- **[Agora](https://daniprol.github.io/SalmOS/apps/drawer/#agora)** is the new name of Discover, the list of apps that people publish. One repository
  can have many apps now, and an address can name a folder, a branch, a tag or a commit.
- **One question with a list**: when an app reads at a service such as Cloudflare, you see everything that it reads and answer once. Changes there still ask each time.
- **Apps can tell you something** with a notification, and add websites that you name, after your yes.
- **Large files**: 10 MB of text and 50 MB of Excel or Word, instead of 1 MB. DataQuery takes much larger ones.
- **An app that crashes** no longer takes the desktop with it. Word and Excel files are read in a small program of their own.
- **Chinese, Japanese and other input methods** show what you type at the caret, with their list below it.

## Good to know

- Apps in Agora that are in a folder of a repository need this version. 0.4.0 doesn't show them.
- `.md` files open in Write now, tables in Sheets, and other texts in Code. `.txt` files still open in Notes.
- The programs are not signed, so Windows or a virus scanner may ask about them.

## Not tested yet

- The files that Write and Sheets save, in Word and Excel themselves. LibreOffice and other libraries read them well.
- The new apps by hand on Windows, where only automatic tests ran, and macOS at all.
- Cloud Status with a real Cloudflare account.
- Agents in the new apps with a key of your own. They were tried with real Claude models over another connection.

[What it can't do yet](https://daniprol.github.io/SalmOS/how-it-works/limits/) has the whole list.
