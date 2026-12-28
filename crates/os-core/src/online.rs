//! The small server of SalmOS, in `crates/os-server`. It lists apps, says who has which handle, and keeps
//! sealed messages until their receiver is there.
//!
//! It has no passwords. Who may do something is proved with a signature, see [`Signed`]. Whoever wants can
//! show with GitHub who they are, and only somebody who did that can publish.
//! SalmOS works without it: only what is named above is missing then.
//!
//! | Request | Body | Answer |
//! | :-- | :-- | :-- |
//! | `GET /api/apps?words=trip` | [`Search`], in the address | `Vec<Listing>`, the best first |
//! | `POST /api/apps` | [`Signed`] with a [`Publish`] | [`Listing`]. The server reads `salmos.json` from the repository itself |
//! | `POST /api/apps/got` | [`Got`] | Nothing |
//! | `GET /api/checks` | | `Vec<Check>`, the newest first |
//! | `POST /api/checks` | [`Signed`] with a [`CheckWish`] | Nothing. Only the maker of SalmOS may do it |
//! | `GET /api/people?words=ana` | | `Vec<Found>`, the best first |
//! | `PUT /api/people/<handle>` | [`Signed`] with a [`Card`] | Nothing. The first key gets the handle |
//! | `POST /api/people` | [`Signed`] with a [`Leave`] | Nothing. The card and the letters that wait are gone |
//! | `POST /api/github` | [`Signed`] with a [`GitHubWish`] | [`GitHubState`] |
//! | `POST /api/box` | [`Signed`] with an [`Envelope`] | Nothing |
//! | `POST /api/box/open` | [`Signed`] with an [`OpenBox`] | `Vec<Signed>` with an [`Envelope`] each, oldest first |
//!
//! Anything else than status 200 has [`Problem`] as its body.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::checks::{Check, CheckWish};
use crate::error::OsError;
use crate::package::{Package, PackageKind};
use crate::people::{Card, Person};

/// How old the time in an [`OpenBox`] or a [`Card`] may be, so that nobody can send an old one again.
pub const MAX_AGE_MS: u64 = 5 * 60 * 1000;
/// How long the server keeps an envelope that nobody fetches.
pub const KEPT_DAYS: u64 = 14;
/// The largest body of a request.
pub const MAX_BODY: usize = 1024 * 1024;

/// An app in Agora, the marketplace. The code stays in the repository.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Listing {
    /// Its [`crate::package::Address`], such as `ana/trips` or `ana/apps/trips@beta`.
    pub repo: String,
    /// What `salmos.json` says, without files.
    pub package: Package,
    /// The commit that the server saw.
    pub commit: String,
    /// The address names a tag or a commit, so whoever gets it stays at this version.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_fixed: bool,
    /// When it last had a new version.
    pub at_ms: u64,
    /// How many people got it.
    #[serde(default)]
    pub used: u64,
    /// Of the files that the server saw, see [`crate::checks::fingerprint`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fingerprint: String,
    /// When SalmOS checked exactly these files. `None` when nobody did, as with most apps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_ms: Option<u64>,
}

/// What to look for in Agora. Empty fields leave nothing out.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    /// All of them have to be in the name, the line about it, the tags or the repository.
    pub words: String,
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<PackageKind>,
    /// The newest first, instead of what most people use.
    pub newest: bool,
    /// Whoever asks can get an app from a folder or a version of a repository, and knows the word `site:*`. SalmOS
    /// 0.4.0 can't, so it doesn't say so, and the server leaves these apps out.
    pub folders: bool,
    /// Whoever asks knows what a skill is. SalmOS 0.5.0 doesn't, so the server leaves them out for it.
    pub skills: bool,
}

/// What the person does in Agora. Each `repo` is a [`crate::package::Address`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum MarketAction {
    /// `=> apps_found { search, apps }`, with a [`Listing`] each, or with `problem`
    Find { search: Search },
    /// `=> app_published { repo, listing }`, or with `problem`
    /// `files` are those of a skill, see [`Publish`].
    Publish { repo: String, files: Vec<String> },
    /// Says that the person got an app. Nothing comes back.
    Got { repo: String },
    /// Gives an app the mark "Checked by SalmOS", or takes it back.
    /// `=> app_checked { app }`, or with `problem`
    Check { wish: CheckWish },
}

/// Puts an app into Agora, or tells it about a new version. Only the owner of the repository on GitHub may do it.
/// Each folder is an app of its own, and there is one version of each: another one takes its place.
/// When `salmos.json` is gone, or has the tag `unlisted`, the same request takes the app out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publish {
    pub repo: String,
    /// The files of a skill, by their paths in its folder. Only the API of GitHub could tell the server which there
    /// are, and that one answers too rarely. The server reads each of them itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The way to the server fills it in.
    pub at_ms: u64,
}

/// Somebody takes their own card away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leave {
    /// Their handle. Nothing else that people sign has a field with this name, so nobody can send a card that they
    /// found as a wish to delete it.
    pub leaves: String,
    pub at_ms: u64,
}

/// What somebody wants about their account on GitHub. The one who signs it gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubWish {
    pub step: GitHubStep,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitHubStep {
    /// Asks GitHub for a code, which the person types there.
    Begin,
    /// Whether they did that already, and which account they have.
    Look,
    /// The server forgets the account.
    Forget,
}

/// What the server knows about somebody's account on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum GitHubState {
    #[default]
    Nobody,
    /// Until the person types the code at this address. Nobody looks again before `pause_ms` went by.
    Waits { code: String, address: String, pause_ms: u64 },
    /// GitHub says that this is their account.
    Known {
        login: String,
        /// They may mark apps as checked, see [`crate::checks`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        can_check: bool,
    },
}

/// The beginning of every address at GitHub.
pub const GITHUB: &str = "https://github.com/";

/// Somebody whom a search found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// A [`Card`].
    pub card: Signed,
    /// Their account on GitHub. Only the server says it, so it is not in the card.
    #[serde(default)]
    pub github: Option<String>,
}

/// A text as a search compares it: in small letters and without accents, so that `jose` finds `José`.
pub fn plain(text: &str) -> String {
    let without_accent = |letter: char| match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    };
    // Some computers write an accent as a letter of its own.
    let is_accent = |it: &char| ('\u{300}'..='\u{36f}').contains(it);
    text.to_lowercase().chars().filter(|it| !is_accent(it)).map(without_accent).collect()
}

/// Somebody got an app, so that others see how many people use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Got {
    pub repo: String,
    /// The SHA-256, in hex, of something that only this person knows and of the app. So each person
    /// counts once, and the server can't tell which apps the same person has.
    pub who: String,
}

/// A text that somebody signed. The signature is about exactly these bytes, so nobody has to agree on how
/// JSON is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signed {
    /// JSON.
    pub text: String,
    /// The public Ed25519 key, in base64.
    pub key: String,
    /// In base64.
    pub signature: String,
}

/// A message on its way. The server sees who gets it and how long it is, and not what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: String,
    /// The `key` of the receiver.
    pub to: String,
    pub at_ms: u64,
    /// A [`crate::PeerMessage`] as JSON, sealed for the receiver's `seal_key`, in base64.
    pub sealed: String,
}

/// Fetches what waits for the key that signed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenBox {
    pub at_ms: u64,
    /// The ids of the envelopes that arrived the last time. Now the server can forget them.
    pub arrived: Vec<String>,
}

/// Why the server said no, in English.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub problem: String,
}

/// Something from another person that is already opened, and whose signature is right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrived {
    pub id: String,
    /// The key of the sender.
    pub from: String,
    pub at_ms: u64,
    /// A [`crate::PeerMessage`] as JSON.
    pub text: String,
}

/// A text for somebody, before it is sealed.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub to: Card,
    /// A [`crate::PeerMessage`] as JSON.
    pub text: String,
}

/// A request to the server, which takes a while.
pub type Call<In, Out> = Arc<dyn Fn(In) -> Result<Out, OsError> + Send + Sync>;

/// The way to the server. Each function takes as long as it needs, and signs and seals by itself: the
/// private keys never leave it.
#[derive(Clone)]
pub struct Online {
    pub find_apps: Call<Search, Vec<Listing>>,
    pub publish: Call<Publish, Listing>,
    /// Says that the person got the app from this address.
    pub got: Call<String, ()>,
    /// Every app that SalmOS checked. It asks for all of them, so that the server never learns which app somebody
    /// looks at.
    pub checks: Call<(), Vec<Check>>,
    pub check: Call<CheckWish, ()>,
    /// Takes words that are in the name, the handle or the account on GitHub. The best is the first.
    pub find_people: Call<String, Vec<Person>>,
    /// Puts the person's own card there, and returns it with their keys.
    pub keep_card: Call<Card, Card>,
    /// Takes the card with this handle away again.
    pub delete_card: Call<String, ()>,
    /// [`GitHubStep::Begin`] also opens the page of GitHub in the web browser of this computer.
    pub github: Call<GitHubStep, GitHubState>,
    /// Sends a text.
    pub send: Call<Outgoing, ()>,
    /// What arrived since the last time.
    pub receive: Arc<dyn Fn() -> Result<Vec<Arrived>, OsError> + Send + Sync>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_needs_no_accents() {
        for (text, same) in [("José", "jose"), ("Jose\u{301}", "jose"), ("ÑUÑEZ", "nunez")] {
            assert_eq!(plain(text), same);
        }
        assert_eq!(plain("鮭 @ana-1"), "鮭 @ana-1");
    }
}
