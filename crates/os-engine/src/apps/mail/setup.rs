//! Connecting an account: the address first, then the password, and the servers only when nobody knows
//! them.

use os_core::mail::{MailAccount, MailSecurity, MailServer, MailSignIn, mail_key};
use os_core::{ButtonKind, Command, MailAction, Message, TextStyle, UiNode, tr, tr_with};
use serde_json::json;

use super::changes::browse;
use super::model::{Model, Page, mail};
use crate::apps::widgets::{button, column, dim, input, row, scroll, section, send, spaced, text};

const SECURITIES: [MailSecurity; 3] =
    [MailSecurity::Tls, MailSecurity::StartTls, MailSecurity::None];
/// Where people make an id for a program of their own at Microsoft.
const MICROSOFT_PAGE: &str = "https://entra.microsoft.com";

/// What the person fills in.
#[derive(Default)]
pub struct Form {
    /// The account is there already and gets another password or other servers.
    is_old: bool,
    account: MailAccount,
    ports: [String; 2],
    provider: String,
    key_page: String,
    /// The servers of this address were found, or guessed.
    is_found: bool,
    shows_servers: bool,
    /// What the engine does now, in words.
    pub busy: String,
    pub problem: String,
}

impl Form {
    pub fn of(account: &MailAccount) -> Form {
        let mut form = Form { is_old: true, is_found: true, ..Form::default() };
        form.take_account(account.clone());
        form
    }

    fn take_account(&mut self, account: MailAccount) {
        self.ports = [&account.incoming, &account.outgoing].map(|it| it.port.to_string());
        self.account = account;
    }

    /// The servers for the address, as far as anybody knows them.
    pub fn take_found(
        &mut self,
        found: MailAccount,
        provider: String,
        key_page: String,
        is_sure: bool,
    ) {
        self.busy.clear();
        // The person may have written another address in the meantime.
        if found.address != self.account.address.trim() {
            return;
        }
        let name = std::mem::take(&mut self.account.name);
        self.take_account(MailAccount { name, ..found });
        (self.provider, self.key_page, self.is_found) = (provider, key_page, true);
        self.shows_servers = !is_sure;
    }
}

impl Model {
    /// The page for a new account.
    pub fn show_setup(&mut self) -> Vec<Command> {
        let name = self.accounts.first().map(|it| it.account.name.clone()).unwrap_or_default();
        let account = MailAccount { name, ..MailAccount::default() };
        self.leave_for(Page::Setup(Box::new(Form { account, ..Form::default() })))
    }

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
            label: if form.is_found { tr("Connect") } else { tr("Next") }.into(),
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
        let place = match self.keys_go_to.as_str() {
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

    fn has_password(&self, form: &Form) -> bool {
        self.secrets.contains(&mail_key(&form.account.id))
    }

    pub fn use_setup(&mut self, msg: &Message) -> Vec<Command> {
        let Page::Setup(form) = &mut self.page else { return Vec::new() };
        let value = || msg.text("value").unwrap_or_default().to_string();
        let account = &mut form.account;
        match msg.msg_type.as_str() {
            "account_name" => account.name = value(),
            "address" => {
                account.address = value();
                form.is_found = false;
                form.problem.clear();
            }
            "client" => account.client = value(),
            "login" => account.login = value(),
            "incoming_host" => account.incoming.host = value(),
            "outgoing_host" => account.outgoing.host = value(),
            "incoming_port" => form.ports[0] = value(),
            "outgoing_port" => form.ports[1] = value(),
            "incoming_security" | "outgoing_security" => {
                let chosen = msg.index("index").and_then(|at| SECURITIES.get(at).copied());
                let is_incoming = msg.msg_type.starts_with("incoming");
                let server =
                    if is_incoming { &mut account.incoming } else { &mut account.outgoing };
                server.security = chosen.unwrap_or_default();
            }
            "servers" => form.shows_servers = true,
            "page" => {
                let is_microsoft = account.sign_in == MailSignIn::Microsoft;
                return vec![browse(if is_microsoft { MICROSOFT_PAGE } else { &form.key_page })];
            }
            "cancel" => return self.cancel_setup(),
            "connect" => return self.connect(),
            _ => {}
        }
        // Enter in one of the lines is the same as the button.
        if msg.payload["submit"] == true { self.connect() } else { Vec::new() }
    }

    fn connect(&mut self) -> Vec<Command> {
        let has_password = matches!(&self.page, Page::Setup(form) if self.has_password(form));
        let Page::Setup(form) = &mut self.page else { return Vec::new() };
        if !form.busy.is_empty() {
            return Vec::new();
        }
        form.problem.clear();
        let account = &mut form.account;
        if !form.is_found {
            account.address = account.address.trim().into();
            let address = account.address.clone();
            let is_address = address.split_once('@').is_some_and(|(name, domain)| {
                !name.is_empty() && domain.contains('.') && !address.contains(char::is_whitespace)
            });
            // A server on this computer can have a short name.
            if !is_address && !address.ends_with("@localhost") {
                form.problem = tr("Write your whole address, such as ana@example.org").into();
                return Vec::new();
            }
            form.busy = tr("Looking for the servers of this address…").into();
            return vec![mail(MailAction::FindServers { address })];
        }
        let ports = form.ports.each_ref().map(|port| port.trim().parse::<u16>());
        let [Ok(incoming), Ok(outgoing)] = ports else {
            form.shows_servers = true;
            form.problem = tr("A port is a number, usually 993 and 465").into();
            return Vec::new();
        };
        (account.incoming.port, account.outgoing.port) = (incoming, outgoing);
        let account = account.clone();
        if account.sign_in == MailSignIn::Microsoft {
            if account.client.trim().is_empty() {
                form.problem = tr("Enter the id that Microsoft gave you").into();
                return Vec::new();
            }
            form.busy = tr("Waiting for you in your web browser…").into();
            return vec![mail(MailAction::SignIn { account })];
        }
        if !has_password {
            form.problem = tr("Type your password in its field and press Enter first").into();
            return Vec::new();
        }
        self.add_account()
    }

    /// Tries both servers. The account is there when both let the person in.
    pub fn add_account(&mut self) -> Vec<Command> {
        let Page::Setup(form) = &mut self.page else { return Vec::new() };
        form.busy = tr("Trying the servers…").into();
        vec![mail(MailAction::AddAccount { account: form.account.clone() })]
    }

    /// A password without an account is of no use to anybody.
    fn cancel_setup(&mut self) -> Vec<Command> {
        let Page::Setup(form) = std::mem::take(&mut self.page) else { return Vec::new() };
        let key = mail_key(&form.account.id);
        let is_left = !form.is_old && self.account(&form.account.id).is_none();
        match is_left && self.secrets.contains(&key) {
            true => vec![send("os.secret", json!({ "name": key, "value": "" }))],
            false => Vec::new(),
        }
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
