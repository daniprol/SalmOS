//! What the page for connecting an account looks like.

use os_core::mail::{MailSecurity, MailServer, MailSignIn, mail_key};
use os_core::{ButtonKind, TextStyle, UiNode, tr, tr_with};

use super::model::Model;
use super::setup::{Form, MICROSOFT_PAGE, SECURITIES};
use crate::apps::widgets::{button, column, dim, input, row, scroll, section, spaced, text};

impl Model {
    pub fn view_setup(&self, form: &Form) -> UiNode {
        let title = match form.is_old {
            true => tr_with("Sign in to {address}", &[("address", &form.account.address)]),
            false => tr("Connect your mail").into(),
        };
        let mut parts = vec![text(title, TextStyle::Heading)];
        if !form.is_old {
            parts.push(dim(tr(
                "Your letters stay where they are. SalmOS keeps a copy on this computer, so that reading \
                 and searching are fast and work without a network.",
            )));
            parts.push(section(
                tr("Your name"),
                vec![input(
                    "account_name",
                    &form.account.name,
                    tr("As others see it, such as Ana Lopez"),
                )],
            ));
            parts.push(section(
                tr("Your address"),
                vec![input("address", &form.account.address, "ana@example.org")],
            ));
        }
        if form.is_found {
            parts.extend(self.view_sign_in(form));
            if form.shows_servers {
                parts.push(view_servers(form));
            }
        }
        let is_busy = !form.busy.is_empty();
        let mut buttons = vec![UiNode::Button {
            id: "connect".into(),
            label: if form.is_found { tr("Connect") } else { tr("step|Next") }.into(),
            kind: ButtonKind::Primary,
            disabled: is_busy,
            icon: None,
            tip: String::new(),
            active: false,
        }];
        if !self.accounts.is_empty() {
            buttons.push(button("cancel", tr("Cancel"), true));
        }
        if form.is_found && !form.shows_servers {
            buttons.push(UiNode::button("servers", tr("Change the servers"), ButtonKind::Plain));
        }
        // These stay on the screen while the rest scrolls.
        let mut below = Vec::new();
        if !form.problem.is_empty() {
            below.push(text(form.problem.clone(), TextStyle::Error));
        }
        if is_busy {
            below.push(dim(form.busy.clone()));
        }
        below.push(row(buttons));
        spaced(8, vec![scroll("setup", vec![spaced(16, parts)]), column(below)])
    }

    fn view_sign_in(&self, form: &Form) -> Vec<UiNode> {
        if form.account.sign_in == MailSignIn::Microsoft {
            return vec![section(
                "Microsoft",
                vec![
                    dim(tr(
                        "Microsoft lets no program in with a password. You sign in on its page, in your own \
                     web browser.",
                    )),
                    dim(tr_with(
                        "SalmOS is not registered there, so it needs an id of your own, which is free. Make it at \
                     {page}: App registrations, New registration, accounts in any directory and personal \
                     accounts, platform Mobile and desktop, address http://localhost.",
                        &[("page", &MICROSOFT_PAGE)],
                    )),
                    row(vec![button("page", tr("Open the page"), true)]),
                    input("client", &form.account.client, tr("The application (client) ID")),
                ],
            )];
        }
        let mut parts = Vec::new();
        if !form.key_page.is_empty() {
            let name = match form.provider.as_str() {
                "" => &form.account.incoming.host,
                name => name,
            };
            parts.push(dim(tr_with(
                "{name} wants a password that is only for SalmOS, and not your usual one. You make it at \
                 {page} and can take it back there at any time.",
                &[("name", &name), ("page", &form.key_page)],
            )));
            parts.push(row(vec![button("page", tr("Open the page"), true)]));
        }
        let is_kept = self.has_password(form);
        let example = match is_kept {
            true => tr("Type another password to replace it, and press Enter"),
            false => tr("Type your password and press Enter"),
        };
        let key = mail_key(&form.account.id);
        let mut field = input(&format!("os.secret:{key}"), "", example);
        if let UiNode::Input { secret, .. } = &mut field {
            *secret = true;
        }
        parts.push(field);
        let place = match self.from_os.keys_go_to.as_str() {
            "" => tr("a safe place"),
            place => place,
        };
        parts.push(dim(match is_kept {
            true => tr_with("Your password is saved in {place}", &[("place", &place)]),
            false => tr_with(
                "It is kept in {place}. No app and no agent can read it.",
                &[("place", &place)],
            ),
        }));
        let title = match form.provider.as_str() {
            "" => tr("Password").to_string(),
            name => tr_with("Password for {name}", &[("name", &name)]),
        };
        vec![section(&title, parts)]
    }
}

fn view_servers(form: &Form) -> UiNode {
    let server = |name: &str, title: &str, server: &MailServer, port: &str, example: &str| {
        section(
            title,
            vec![row(vec![
                input(&format!("{name}_host"), &server.host, example),
                input(&format!("{name}_port"), port, tr("Port")),
                UiNode::Select {
                    id: format!("{name}_security"),
                    options: SECURITIES.map(|it| security_in_words(it).to_string()).to_vec(),
                    selected_index: SECURITIES
                        .iter()
                        .position(|it| *it == server.security)
                        .unwrap_or(0),
                },
            ])],
        )
    };
    let [incoming, outgoing] = &form.ports;
    let mut parts = vec![
        server(
            "incoming",
            tr("Server for getting mail (IMAP)"),
            &form.account.incoming,
            incoming,
            "imap.example.org",
        ),
        server(
            "outgoing",
            tr("Server for sending mail (SMTP)"),
            &form.account.outgoing,
            outgoing,
            "smtp.example.org",
        ),
        section(
            tr("Name for signing in"),
            vec![input("login", &form.account.login, tr("Usually your address"))],
        ),
    ];
    if form.account.incoming.security == MailSecurity::None
        || form.account.outgoing.security == MailSecurity::None
    {
        parts.push(dim(tr("Without encryption it works only with a server on this computer.")));
    }
    spaced(12, parts)
}

fn security_in_words(security: MailSecurity) -> &'static str {
    match security {
        MailSecurity::Tls => tr("Encrypted (TLS)"),
        MailSecurity::StartTls => tr("Encrypted (STARTTLS)"),
        MailSecurity::None => tr("Not encrypted"),
    }
}
