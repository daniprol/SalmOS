//! Connecting an account: the address first, then the password, and the servers only when nobody knows
//! them.

use os_core::mail::{MailAccount, MailSecurity, MailSignIn, mail_key};
use os_core::{Command, MailAction, Message, tr};

use super::model::{Model, Page, mail};
use crate::apps::widgets::browse;
use crate::apps::widgets::forget_secret;

pub const SECURITIES: [MailSecurity; 3] =
    [MailSecurity::Tls, MailSecurity::StartTls, MailSecurity::None];
/// Where people make an id for a program of their own at Microsoft.
pub const MICROSOFT_PAGE: &str = "https://entra.microsoft.com";

/// What the person fills in.
#[derive(Default)]
pub struct Form {
    /// The account is there already and gets another password or other servers.
    pub is_old: bool,
    pub account: MailAccount,
    pub ports: [String; 2],
    pub provider: String,
    pub key_page: String,
    /// The servers of this address were found, or guessed.
    pub is_found: bool,
    pub shows_servers: bool,
    /// The person wanted to connect before the password was there.
    pub waits_for_password: bool,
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

    pub fn has_password(&self, form: &Form) -> bool {
        self.from_os.secrets.contains(&mail_key(&form.account.id))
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
        form.waits_for_password = !has_password;
        if !has_password {
            form.problem = tr("Type your password in its field and press Enter first").into();
            return Vec::new();
        }
        self.add_account()
    }

    /// The password is in its safe place now. When there is nothing else to fill in, Enter there was the last step.
    pub fn take_password(&mut self, key: &str) -> Vec<Command> {
        let Page::Setup(form) = &self.page else { return Vec::new() };
        let is_last = form.waits_for_password || !form.shows_servers;
        let is_for_it = form.is_found && mail_key(&form.account.id) == key;
        if is_last && is_for_it { self.connect() } else { Vec::new() }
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
        if is_left && self.from_os.secrets.contains(&key) {
            vec![forget_secret(&key)]
        } else {
            Vec::new()
        }
    }
}
