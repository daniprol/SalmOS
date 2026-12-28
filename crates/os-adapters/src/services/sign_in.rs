//! Lets the person sign in at a service in their own web browser: OAuth 2 for installed programs, with
//! PKCE. The service sends the browser back to an address on this computer, where SalmOS listens for a
//! few minutes: <https://developers.google.com/identity/protocols/oauth2/native-app>.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use os_core::{OsError, Service, SignIn, SignInPage, TellPage, tr, tr_with};
use url::Url;

use super::tokens::{ask, own_client};
use crate::secrets::Keys;

/// How long the person has to sign in.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
const PAUSE: Duration = Duration::from_millis(50);
/// A web browser sends its request at once.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_LINE: u64 = 8 * 1024;

pub fn sign_in(
    keys: &Keys,
    service: &Service,
    scopes: &[String],
    open: &dyn Fn(&str) -> Result<(), OsError>,
) -> Result<(), OsError> {
    let SignIn::Browser(oauth) = &service.sign_in else {
        return Err(OsError::Web(tr_with("{service} needs a key", &[("service", &service.name)])));
    };
    let own = own_client(keys, service, oauth)?;
    let saved = || Ok::<_, OsError>((keys.read(&oauth.client)?, keys.read(&service.key_name())?));
    let before = saved()?;
    let page = PageOf {
        name: &service.name,
        authorize: &oauth.authorize,
        client: &own.id,
        scopes: &scopes.join(" "),
        host: "127.0.0.1",
        // Without these there is only a token for an hour.
        more: &[("access_type", "offline"), ("prompt", "consent")],
    };
    let Code { code, verifier, back } = ask_person(&page, open)?;
    let fields = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("code_verifier", &verifier),
        ("redirect_uri", &back),
    ];
    let answer = ask(service, oauth, &own, &fields)?;
    let refresh = answer["refresh_token"].as_str();
    let refresh = refresh.ok_or_else(|| {
        OsError::Web(tr_with(
            "{service} gave no lasting access. Sign in again",
            &[("service", &service.name)],
        ))
    })?;
    // Whoever signed out while the page was open wants to stay out.
    if saved()? != before {
        let text = tr("your sign-in or your client changed in the meantime. Sign in again");
        return Err(OsError::Web(format!("{}: {text}", service.name)));
    }
    keys.keep(&service.key_name(), refresh)
}

/// A page where the person signs in.
pub struct PageOf<'a> {
    /// The service, for people.
    pub name: &'a str,
    pub authorize: &'a str,
    /// The id of the OAuth client.
    pub client: &'a str,
    pub scopes: &'a str,
    /// How the service calls this computer: `127.0.0.1` or `localhost`.
    pub host: &'a str,
    pub more: &'a [(&'a str, &'a str)],
}

/// What the web browser brings back. All three are needed for a token.
pub struct Code {
    pub code: String,
    pub verifier: String,
    pub back: String,
}

/// Opens the page and waits until the person has signed in there.
pub fn ask_person(
    page: &PageOf,
    open: &dyn Fn(&str) -> Result<(), OsError>,
) -> Result<Code, OsError> {
    let visit = Visit::expect()?;
    let back = visit.address(page.host, "");
    // `state` proves that an answer belongs to this sign-in, and `verifier` that the code is for us.
    let (state, verifier) = (random()?, random()?);
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()));
    let mut fields = vec![
        ("client_id", page.client),
        ("redirect_uri", &back),
        ("response_type", "code"),
        ("scope", page.scopes),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ];
    fields.extend(page.more);
    let url = Url::parse_with_params(page.authorize, fields);
    let url = url.map_err(|error| OsError::Web(format!("{}: {error}", page.name)))?;
    open(url.as_str())?;
    let answer = visit.wait(&state)?;
    let code = answer.query_pairs().find(|(name, _)| name == "code");
    let code = code.map(|(_, code)| code.into_owned()).unwrap_or_default();
    Ok(Code { code, verifier, back })
}

/// The web browser of the person comes back to this computer after a sign-in. This listens for it.
pub struct Visit {
    listener: TcpListener,
    port: u16,
}

impl Visit {
    pub fn expect() -> Result<Self, OsError> {
        let failed = |error: std::io::Error| {
            OsError::Web(tr_with("nobody can sign in here: {error}", &[("error", &error)]))
        };
        let listener = TcpListener::bind("127.0.0.1:0").map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        Ok(Visit { listener, port })
    }

    /// Where the service has to send the web browser.
    pub fn address(&self, host: &str, path: &str) -> String {
        format!("http://{host}:{}{path}", self.port)
    }

    /// The address with which the web browser came back, with a code in it. `state` is what was in the address of
    /// the page.
    pub fn wait(&self, state: &str) -> Result<Url, OsError> {
        wait_for_code(&self.listener, state, Instant::now() + PATIENCE)
    }
}

/// 32 random bytes, in letters that need no quoting anywhere.
fn random() -> Result<String, OsError> {
    let mut bytes = [0; 32];
    rand::fill(&mut bytes)
        .map_err(|_| OsError::Web(tr("this computer has no random numbers").into()))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

/// Answers the web browser until it brings the code. Other programs on this computer can call too, and
/// browsers ask for a picture of the page, so whoever doesn't know `state` counts for nothing.
fn wait_for_code(listener: &TcpListener, state: &str, deadline: Instant) -> Result<Url, OsError> {
    let failed = |error: std::io::Error| {
        OsError::Web(tr_with("the sign-in failed: {error}", &[("error", &error)]))
    };
    listener.set_nonblocking(true).map_err(failed)?;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => match answer(stream, state) {
                Some(Answer::Code(url)) => return Ok(url),
                Some(Answer::Refused(why)) => {
                    return Err(OsError::Web(tr_with(
                        "you were not signed in: {why}",
                        &[("why", &why)],
                    )));
                }
                None => {}
            },
            Err(error) if error.kind() == ErrorKind::WouldBlock => thread::sleep(PAUSE),
            Err(error) => return Err(failed(error)),
        }
    }
    Err(OsError::Web(tr("nobody signed in for five minutes. Try it again").into()))
}

enum Answer {
    /// The whole address, with the code in it.
    Code(Url),
    Refused(String),
}

/// Reads one request, such as `GET /?state=a&code=b HTTP/1.1`, and says something to the person.
fn answer(mut stream: TcpStream, state: &str) -> Option<Answer> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_LINE)).read_line(&mut line).ok()?;
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").and_then(|base| base.join(path)).ok()?;
    let field = |name: &str| {
        let mut fields = url.query_pairs();
        fields.find(|(known, _)| known == name).map(|(_, value)| value.into_owned())
    };
    let is_ours = field("state").as_deref() == Some(state);
    let answer = match (field("code"), field("error")) {
        (Some(_), _) if is_ours => Some(Answer::Code(url)),
        (None, Some(why)) if is_ours => Some(Answer::Refused(why.chars().take(100).collect())),
        _ => None,
    };
    let (status, text) = match &answer {
        Some(Answer::Code(_)) => ("200 OK", tr("SalmOS has your answer. You can close this page.")),
        Some(Answer::Refused(_)) => {
            ("200 OK", tr("SalmOS got no access. You can close this page."))
        }
        None => ("404 Not Found", tr("There is nothing here.")),
    };
    let length = text.len();
    let head = "content-type: text/plain; charset=utf-8\r\nconnection: close\r\ncontent-length:";
    // The person may have closed the page already.
    let _ = write!(stream, "HTTP/1.1 {status}\r\n{head} {length}\r\n\r\n{text}");
    answer
}

/// Opens the page for a sign-in, and tells where it is. Without a web browser the person can still open it in one.
pub fn show_page(page: &str, open: &dyn Fn(&str) -> Result<(), OsError>, tell: &TellPage) {
    let is_open = open(page).is_ok();
    tell(SignInPage { address: page.into(), is_open });
}

/// Opens a page in the web browser that the person uses.
pub fn open_browser(url: &str) -> Result<(), OsError> {
    let (program, before): (_, &[&str]) = if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    let mut command = Command::new(program);
    command.args(before).arg(url);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = command.spawn();
    let mut child = child.map_err(|error| {
        OsError::Web(tr_with(
            "the web browser could not be opened with `{program}`: {error}",
            &[("program", &program), ("error", &error)],
        ))
    })?;
    // It can go on as long as the browser is open.
    thread::spawn(move || child.wait());
    Ok(())
}
