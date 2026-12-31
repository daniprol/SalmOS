"""Looks into the mailboxes of the test server, and fills them with old letters."""

import email
import email.header
import email.policy
import imaplib
import random
import socket
import ssl
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
from email.utils import format_datetime

PASSWORD = "salmos-test"
IMAP_PORT = 3993
FOLDERS = ["INBOX", "Archive", "Sent", "Projects", "Projects/Málaga"]
PEOPLE = ["Lucía Pérez <lucia@office.test>", "Ben <ben@salmos.test>", "林 小雨 <lin@office.test>",
          '"Doe, John" <john@office.test>', "News <news@paper.test>", "billing@power.test"]
SUBJECTS = ["Dinner on Friday", "Invoice {n}", "Número de cuenta", "Re: roof repair", "会议记录",
            "Your ticket to Lisbon", "Notes from today", "[team] Release {n}", ""]
WORDS = "roof invoice meeting train garden paper number friday contract answer question photo".split()


def mailbox(address):
    # It is on this computer, so its own certificate is fine.
    trust = ssl._create_unverified_context()
    box = imaplib.IMAP4_SSL("localhost", IMAP_PORT, ssl_context=trust, timeout=30)
    # Without this, each letter that goes there waits 40 ms.
    box.socket().setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    box.login(address, PASSWORD)
    return box


def in_imap(name):
    """The name of a folder as IMAP writes it. Only what `FOLDERS` needs."""
    return '"' + name.replace("á", "&AOE-") + '"'


def fill(address, count):
    """Letters of the last two years. The same count gives the same letters."""
    chance = random.Random(count)
    now = datetime.now(timezone.utc).replace(microsecond=0)
    box = mailbox(address)
    delimiter = box.list()[1][0].decode().split('"')[1]
    folders = [in_imap(name.replace("/", delimiter)) for name in FOLDERS]
    for folder in folders[1:]:
        # Some of them are there already.
        box.create(folder)
        box.subscribe(folder)
    conversations = []
    for number in range(count):
        at = now - timedelta(minutes=(count - number) * (2 * 365 * 24 * 60 // count))
        letter = EmailMessage(policy=email.policy.SMTP)
        folder = chance.choices(folders, [6, 3, 2, 1, 1])[0]
        is_own = folder == '"Sent"'
        sender = chance.choice(PEOPLE)
        letter["From"], letter["To"] = (address, sender) if is_own else (sender, address)
        letter["Date"] = format_datetime(at)
        letter["Message-ID"] = f"<fill-{number}-{int(at.timestamp())}@office.test>"
        if conversations and chance.random() < 0.3:
            before, subject = chance.choice(conversations[-20:])
            letter["In-Reply-To"] = letter["References"] = before
            letter["Subject"] = subject if subject.startswith("Re: ") else f"Re: {subject}"
        else:
            letter["Subject"] = chance.choice(SUBJECTS).format(n=number)
        conversations.append((letter["Message-ID"], letter["Subject"]))
        text = "\n\n".join(" ".join(chance.choices(WORDS, k=30)).capitalize() + "." for _ in range(3))
        letter.set_content(text)
        if chance.random() < 0.4:
            letter.add_alternative(f"<p><b>{number}</b></p><p>{text}</p>", subtype="html")
        if chance.random() < 0.1:
            data = chance.randbytes(20_000)
            letter.add_attachment(data, maintype="application", subtype="pdf", filename=f"Año {number}.pdf")
        flags = "\\Seen" if is_own or number < count - 20 else ""
        flags += " \\Flagged" if chance.random() < 0.05 else ""
        done, answer = box.append(folder, flags.strip(), at, letter.as_bytes())
        if done != "OK":
            raise SystemExit(f"{folder}: {answer}")
    box.logout()
    print(f"{address} has {count} more letters.")


def show(address):
    box = mailbox(address)
    for line in box.list()[1]:
        flags, _, name = line.decode().partition(") ")
        name = name.split(" ", 1)[1].strip('"')
        found, count = box.select(f'"{name}"', readonly=True)
        if found != "OK":
            continue
        print(f"{name}  {flags[1:]}  {int(count[0])} letters")
        if int(count[0]) == 0:
            continue
        first = max(1, int(count[0]) - 9)
        _, parts = box.fetch(f"{first}:*", "(UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)])")
        for part in parts:
            if isinstance(part, tuple):
                head = email.message_from_bytes(part[1], policy=email.policy.default)
                marks = part[0].decode().split("FLAGS (")[1].split(")")[0]
                print(f"    {head['from']} | {head['subject']} | {marks}")
    box.logout()
