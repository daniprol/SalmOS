//! Signing in with GitHub, with a stand-in for GitHub.

use os_core::online::{GitHubState, GitHubStep, GitHubWish};

use super::*;
use crate::Ask;

/// Knows one sign-in at a time.
#[derive(Clone, Default)]
pub struct GitHub(Arc<Mutex<Page>>);

#[derive(Default)]
struct Page {
    /// Who typed the code: the number and the name of the account.
    user: Option<(u64, String)>,
    /// What GitHub says as long as nobody did.
    error: &'static str,
}

impl GitHub {
    fn typed(&self, id: u64, login: &str) {
        self.0.lock().unwrap().user = Some((id, login.into()));
    }

    fn says(&self, error: &'static str) {
        *self.0.lock().unwrap() = Page { user: None, error };
    }

    pub fn answer(&self, ask: &Ask) -> Option<String> {
        let page = self.0.lock().unwrap();
        let answer = match (ask.address.as_str(), &ask.form, &ask.token) {
            ("https://github.com/login/device/code", Some(form), None) => {
                assert_eq!(form, "client_id=app-1");
                json!({
                    "device_code": "secret 1", "user_code": "WDJB-MJHT", "expires_in": 900, "interval": 5,
                    "verification_uri": "https://github.com/login/device",
                })
            }
            ("https://github.com/login/oauth/access_token", Some(form), None) => {
                let grant = "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code";
                assert_eq!(form, &format!("client_id=app-1&device_code=secret%201&{grant}"));
                match &page.user {
                    Some(_) => json!({ "access_token": "token-1", "scope": "" }),
                    None => json!({ "error": page.error }),
                }
            }
            ("https://api.github.com/user", None, Some(token)) => {
                assert_eq!(token, "token-1");
                let (id, login) = page.user.clone().unwrap();
                json!({ "id": id, "login": login })
            }
            _ => return None,
        };
        Some(answer.to_string())
    }
}

impl World {
    fn github(&self, person: &Person, step: GitHubStep) -> (u16, GitHubState) {
        let wish = GitHubWish { step, at_ms: self.clock.load(Ordering::Relaxed) };
        let (status, answer) = self.ask("POST", "/api/github", person.sign(wish));
        (status.as_u16(), serde_json::from_value(answer).unwrap_or_default())
    }

    pub fn sign_in(&self, person: &Person, id: u64, login: &str) {
        self.github.says("authorization_pending");
        assert_eq!(self.github(person, GitHubStep::Begin).0, 200);
        self.github.typed(id, login);
        let known = GitHubState::Known { login: login.into(), can_check: id == 99 };
        assert_eq!(self.github(person, GitHubStep::Look), (200, known));
    }

    fn login(&self, person: &Person) -> Option<String> {
        match self.github(person, GitHubStep::Look).1 {
            GitHubState::Known { login, .. } => Some(login),
            _ => None,
        }
    }
}

#[test]
fn a_person_types_a_code_and_the_server_knows_their_account() {
    let world = World::new();
    let ana = Person::new(1);
    assert_eq!(world.github(&ana, GitHubStep::Look), (200, GitHubState::Nobody));
    world.github.says("authorization_pending");
    let waits = |pause_ms| GitHubState::Waits {
        code: "WDJB-MJHT".into(),
        address: "https://github.com/login/device".into(),
        pause_ms,
    };
    assert_eq!(world.github(&ana, GitHubStep::Begin), (200, waits(5_000)));
    assert_eq!(world.github(&ana, GitHubStep::Look), (200, waits(5_000)));
    world.github.says("slow_down");
    assert_eq!(world.github(&ana, GitHubStep::Look), (200, waits(10_000)));
    world.github.typed(7, "Ana-R");
    assert_eq!(world.login(&Person::new(2)), None, "it is only for the key that asked");
    assert_eq!(world.login(&ana).as_deref(), Some("Ana-R"));
    assert_eq!(world.login(&ana).as_deref(), Some("Ana-R"), "GitHub isn't asked again");
    assert_eq!(world.github(&ana, GitHubStep::Forget), (200, GitHubState::Nobody));
    assert_eq!(world.login(&ana), None);
}

#[test]
fn a_sign_in_that_failed_is_over() {
    let world = World::new();
    let ana = Person::new(1);
    for error in ["access_denied", "expired_token"] {
        world.github.says("authorization_pending");
        world.github(&ana, GitHubStep::Begin);
        world.github.says(error);
        assert_eq!(world.github(&ana, GitHubStep::Look).0, 424);
        assert_eq!(world.github(&ana, GitHubStep::Look), (200, GitHubState::Nobody));
    }
}

#[test]
fn one_account_belongs_to_one_person() {
    let world = World::new();
    let (old, new, other) = (Person::new(1), Person::new(2), Person::new(3));
    world.sign_in(&old, 7, "ana");
    world.sign_in(&new, 7, "ana");
    assert_eq!((world.login(&old), world.login(&new)), (None, Some("ana".into())));
    // Ana has another name now, and somebody else took the old one.
    world.sign_in(&other, 8, "Ana");
    assert_eq!((world.login(&new), world.login(&other)), (None, Some("Ana".into())));
}

#[test]
fn nobody_signs_in_for_somebody_else_or_with_an_old_letter() {
    let world = World::new();
    let ana = Person::new(1);
    let mut wish = ana.sign(GitHubWish { step: GitHubStep::Begin, at_ms: NOW });
    wish["key"] = json!(Person::new(2).key());
    assert_eq!(world.problem("POST", "/api/github", wish).0, 401);
    let wish = ana.sign(GitHubWish { step: GitHubStep::Forget, at_ms: NOW });
    world.wait(6 * 60 * 1000);
    assert!(world.problem("POST", "/api/github", wish).1.contains("clock"));
}

#[test]
fn a_server_without_an_app_at_github_says_so() {
    let outside = Outside { github_app: String::new(), ..local::outside(None).unwrap() };
    let world = World { server: server(outside), ..World::new() };
    world
        .clock
        .store(std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64, Ordering::Relaxed);
    assert_eq!(world.github(&Person::new(1), GitHubStep::Begin).0, 501);
}
