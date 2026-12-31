#!/usr/bin/env python3
"""A complete mail server for tests, in Docker: Postfix and Dovecot, as many companies and people have them.

    tools/mail-server/mail_server.py start

It has mailboxes for several people, who can write to each other, and nothing leaves it: a letter to any
other address is refused. See README.md beside this file.
"""

import argparse
import os
import shutil
import smtplib
import ssl
import subprocess
import sys
import time
from email.message import EmailMessage
from email.utils import format_datetime, make_msgid
from datetime import datetime, timezone
from pathlib import Path

import letters

NAME = "salmos-mail"
IMAGE = "mailserver/docker-mailserver:16"
HOST = "mail.salmos.test"
PASSWORD = "salmos-test"
PEOPLE = ["ana@salmos.test", "ben@salmos.test", "carla@office.test", "claims@insurance.test"]
# Here, and in the container.
PORTS = {"IMAP": (3993, 993), "IMAP with STARTTLS": (3143, 143), "SMTP": (3465, 465),
         "SMTP with STARTTLS": (3587, 587), "from other servers": (3025, 25)}
FOLDER = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "salmos-mail-server"

# Nothing leaves: only the domains of the mailboxes have a way, and other letters come back as undeliverable.
# These domains are in no DNS, so nobody may ask it about a sender.
POSTFIX = """
default_transport = error:5.1.2 this test server sends nothing outside
relay_transport = error:5.1.2 this test server sends nothing outside
smtpd_sender_restrictions = permit_sasl_authenticated
smtpd_helo_restrictions = permit
smtpd_recipient_restrictions = permit_sasl_authenticated, reject_unauth_destination
smtpd_client_restrictions = permit
postscreen_access_list = cidr:{{0.0.0.0/0 permit}}
"""


def docker(*words, check=True, quiet=True):
    out = subprocess.PIPE if quiet else None
    done = subprocess.run(["docker", *words], stdout=out, stderr=out, text=True)
    if check and done.returncode != 0:
        sys.exit(f"docker {' '.join(words[:2])} failed: {(done.stderr or '').strip()}")
    return done


def need_docker():
    """Starts Docker where nobody else does, such as in a cloud session of a coding agent."""
    if not shutil.which("docker"):
        sys.exit("This needs Docker.")
    if docker("info", check=False).returncode == 0:
        return
    if os.geteuid() != 0 or not shutil.which("dockerd"):
        sys.exit("Docker is not running. Start it first.")
    log = open("/tmp/dockerd.log", "w")
    subprocess.Popen(["dockerd"], stdout=log, stderr=log, start_new_session=True)
    wait("Docker", lambda: docker("info", check=False).returncode == 0, 30)


def wait(what, is_ready, seconds):
    until = time.monotonic() + seconds
    while not is_ready():
        if time.monotonic() > until:
            sys.exit(f"{what} did not start in {seconds} seconds. See: docker logs {NAME}")
        time.sleep(0.3)


def openssl(*words):
    subprocess.run(["openssl", *words], check=True, capture_output=True, cwd=FOLDER / "tls")


def make_certificates():
    """An authority of our own, and a certificate from it for the names of the server."""
    tls = FOLDER / "tls"
    if (tls / "all.pem").exists():
        return
    tls.mkdir(parents=True, exist_ok=True)
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "3650", "-subj",
            "/CN=SalmOS test authority", "-keyout", "ca.key", "-out", "ca.crt")
    openssl("req", "-newkey", "rsa:2048", "-nodes", "-subj", f"/CN={HOST}", "-keyout", "server.key",
            "-out", "server.csr")
    names = f"subjectAltName=DNS:{HOST},DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\n"
    (tls / "names").write_text(names)
    openssl("x509", "-req", "-in", "server.csr", "-CA", "ca.crt", "-CAkey", "ca.key", "-CAcreateserial",
            "-days", "365", "-extfile", "names", "-out", "server.crt")
    # `SSL_CERT_FILE` replaces the usual authorities, so they have to be in it too.
    usual = Path(os.environ.get("SSL_CERT_FILE") or "/etc/ssl/certs/ca-certificates.crt")
    known = usual.read_text() if usual.exists() else ""
    (tls / "all.pem").write_text(known + "\n" + (tls / "ca.crt").read_text())


def start(_):
    need_docker()
    if is_running():
        return tell()
    docker("rm", "-f", NAME, check=False)
    make_certificates()
    config = FOLDER / "config"
    config.mkdir(parents=True, exist_ok=True)
    secret = subprocess.run(["openssl", "passwd", "-6", PASSWORD], check=True, capture_output=True, text=True)
    lines = [f"{person}|{{SHA512-CRYPT}}{secret.stdout.strip()}\n" for person in PEOPLE]
    (config / "postfix-accounts.cf").write_text("".join(lines))
    (config / "postfix-main.cf").write_text(POSTFIX)
    if docker("image", "inspect", IMAGE, check=False).returncode != 0:
        print("Downloading the server, about 300 MB…", flush=True)
        docker("pull", IMAGE, quiet=False)
    settings = {
        "SSL_TYPE": "manual", "SSL_CERT_PATH": "/tls/server.crt", "SSL_KEY_PATH": "/tls/server.key",
        "ENABLE_AMAVIS": "0", "ENABLE_OPENDKIM": "0", "ENABLE_OPENDMARC": "0", "ENABLE_POLICYD_SPF": "0",
        "ENABLE_UPDATE_CHECK": "0", "ENABLE_QUOTAS": "1", "POSTFIX_MESSAGE_SIZE_LIMIT": "10485760",
        # Some computers have no IPv6, and then it would not start.
        "DOVECOT_INET_PROTOCOLS": "ipv4", "POSTFIX_INET_PROTOCOLS": "ipv4", "ONE_DIR": "0", "LOG_LEVEL": "warn",
    }
    words = ["run", "--detach", "--name", NAME, "--hostname", HOST, "--dns", "127.0.0.1",
             "-v", f"{config}:/tmp/docker-mailserver", "-v", f"{FOLDER / 'tls'}:/tls:ro"]
    words += [word for name, value in settings.items() for word in ("-e", f"{name}={value}")]
    # Only this computer reaches it.
    words += [word for here, there in PORTS.values() for word in ("-p", f"127.0.0.1:{here}:{there}")]
    docker(*words, IMAGE)
    wait("The server", is_ready, 90)
    tell()


def is_running():
    state = docker("inspect", "-f", "{{.State.Running}}", NAME, check=False)
    return state.returncode == 0 and state.stdout.strip() == "true" and is_ready()


def is_ready():
    """Every person can get in, by IMAP and SMTP."""
    try:
        for person in PEOPLE:
            letters.mailbox(person).logout()
        with submission() as smtp:
            smtp.login(PEOPLE[0], PASSWORD)
        with smtplib.SMTP("localhost", PORTS["from other servers"][0], timeout=5):
            return True
    except (OSError, EOFError, smtplib.SMTPException, letters.imaplib.IMAP4.error):
        return False


def submission():
    # It is on this computer, so its own certificate is fine.
    trust = ssl._create_unverified_context()
    return smtplib.SMTP_SSL("localhost", PORTS["SMTP"][0], timeout=10, context=trust)


def tell():
    print(f"The mail server runs. Every password is: {PASSWORD}\n")
    print("People:", ", ".join(PEOPLE))
    for name, (here, _) in PORTS.items():
        print(f"  localhost:{here}  {name}")
    print(f"\nIts authority, to test real names: {FOLDER / 'tls' / 'all.pem'} (see README.md)")


def stop(_):
    docker("rm", "-f", "-v", NAME, check=False)
    print("The mail server is gone, with all its letters.")


def add(args):
    docker("exec", NAME, "setup", "email", "add", args.address, PASSWORD)
    wait("The mailbox", lambda: can_enter(args.address), 60)
    print(f"{args.address} has a mailbox now.")


def can_enter(address):
    try:
        letters.mailbox(address).logout()
        return True
    except (OSError, EOFError, letters.imaplib.IMAP4.error):
        return False


def send(args):
    """A letter from anybody to a mailbox here, as it comes from another server."""
    letter = EmailMessage()
    letter["From"], letter["To"], letter["Subject"] = args.sender, ", ".join(args.to), args.subject
    letter["Date"] = format_datetime(datetime.now(timezone.utc))
    letter["Message-ID"] = args.id or make_msgid(domain="outside.test")
    if args.reply_to_id:
        letter["In-Reply-To"] = letter["References"] = args.reply_to_id
    letter.set_content(sys.stdin.read() if args.text == "-" else args.text)
    if args.html:
        letter.add_alternative(Path(args.html).read_text(), subtype="html")
    for file in args.attach:
        name = Path(file).name
        kind = "pdf" if name.endswith(".pdf") else "octet-stream"
        letter.add_attachment(Path(file).read_bytes(), maintype="application", subtype=kind, filename=name)
    with smtplib.SMTP("localhost", PORTS["from other servers"][0], timeout=10) as smtp:
        smtp.send_message(letter)
    print(letter["Message-ID"])


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(required=True, metavar="command")

    def command(name, run, help):
        part = commands.add_parser(name, help=help)
        part.set_defaults(run=run)
        return part

    command("start", start, "start it, or say where it is")
    command("stop", stop, "end it, and forget all letters")
    command("add", add, "make one more mailbox").add_argument("address")
    part = command("send", send, "write to a mailbox from any address, and print the id of the letter")
    part.add_argument("sender", metavar="from")
    part.add_argument("to", nargs="+")
    part.add_argument("--subject", default="Hello")
    part.add_argument("--text", default="Hello!", help="- reads it from stdin")
    part.add_argument("--html", metavar="FILE")
    part.add_argument("--attach", metavar="FILE", action="append", default=[])
    part.add_argument("--id", help="the id of this letter")
    part.add_argument("--reply-to-id", metavar="ID", help="the id of the letter that it answers")
    part = command("fill", lambda args: letters.fill(args.address, args.count), "put old letters into a mailbox")
    part.add_argument("address", nargs="?", default=PEOPLE[0])
    part.add_argument("--count", type=int, default=300)
    part = command("show", lambda args: letters.show(args.address), "list what a mailbox has on the server")
    part.add_argument("address", nargs="?", default=PEOPLE[0])
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
