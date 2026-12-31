# A mail server for tests

A complete mail server in Docker, for work on Mail and on everything that waits for letters. It is
[docker-mailserver](https://docker-mailserver.github.io/docker-mailserver/latest/), so Postfix and Dovecot. It needs Docker and Python,
and starts Docker itself in a cloud session of a coding agent.

```bash
tools/mail-server/mail_server.py start    # ready in about 10 seconds, after the first download
tools/mail-server/mail_server.py stop     # and all its letters are gone
```

`ana@salmos.test`, `ben@salmos.test`, `carla@office.test` and `claims@insurance.test` have mailboxes and can
write to each other. Every password is `salmos-test`. `add dora@new.test` makes one more.

**Nothing leaves it.** A letter to any other address comes back as undeliverable, and only this computer reaches the server.

| Server | Port on `localhost` |
| :-- | :-- |
| IMAP | 3993, or 3143 with STARTTLS |
| SMTP | 3465, or 3587 with STARTTLS |
| SMTP for letters from other servers, without a password | 3025 |

## Letters

```bash
cd tools/mail-server
./mail_server.py send 'Lucía <lucia@somewhere.test>' ana@salmos.test --subject 'Your claim' --text 'We need a photo.'
./mail_server.py fill ana@salmos.test --count 300   # two years of letters in several folders
./mail_server.py show ana@salmos.test               # what is on the server now
```

`send` takes any sender, prints the id of the letter, and answers another letter with `--reply-to-id`. See `send --help`
for files and HTML.

## SalmOS with it

`connect.txt` connects Ana's mailbox without a window. Take a new folder for the data, so that your own mail stays out:

```bash
data=$(mktemp -d)
cat tools/mail-server/connect.txt - <<< 'screenshot mail.png' |
  XDG_CONFIG_HOME="$data" cargo run --no-default-features -- --headless --workspace "$data/files" --data "$data/test.db"
```

A server on `localhost` may have any certificate. To test that SalmOS checks the certificates of others, add
`127.0.0.1 mail.salmos.test` to `/etc/hosts`, use that name, and start SalmOS with
`SSL_CERT_FILE=~/.cache/salmos-mail-server/tls/all.pem`. Without the file it must refuse the server.

## What it can't show

It says nothing about Gmail, Outlook, iCloud or Yahoo. Their sign-in, labels, limits and habits are their own. It also
checks no signature or sender (SPF, DKIM, DMARC), and has no filter for spam.
