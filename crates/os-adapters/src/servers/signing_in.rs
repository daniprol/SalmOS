//! Signs the person in at an added server with OAuth 2, as the protocol wants it: the server says where, and SalmOS
//! introduces itself there, so nobody has to make a client of their own.

use std::sync::{Arc, Mutex};
use std::thread;

use async_trait::async_trait;
use os_core::{OsError, TellPage, tr, tr_with};
use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationRequest, AuthorizationSession, CredentialStore,
    OAuthClientConfig, StoredCredentials,
};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::Place;
use super::saved::{Server, Way};
use super::trouble::Trouble;
use crate::http::is_near;
use crate::lock::lock;
use crate::secrets::Keys;
use crate::services::sign_in::{Visit, show_page};

/// Says who SalmOS is, for servers that read it there. It is in `docs/`, so the public docs have it.
const ABOUT_SALMOS: &str = "https://daniprol.github.io/SalmOS/oauth-client.json";

/// What a sign-in gave, in the keyring. A token that can be renewed is only in memory, because a keyring has little room.
#[derive(Clone)]
struct Kept {
    keys: Arc<Keys>,
    name: String,
    /// The secret of the client, when the server gave one.
    secret: Option<String>,
    now: Arc<Mutex<Option<StoredCredentials>>>,
}

impl Kept {
    fn of(server: &Server, keys: &Arc<Keys>) -> Self {
        Kept { keys: keys.clone(), name: server.sign_in_key(), secret: None, now: Arc::default() }
    }

    fn read(&self) -> Result<Option<Value>, OsError> {
        let saved = self.keys.read(&self.name)?;
        Ok(saved.and_then(|text| serde_json::from_str(&text).ok()))
    }
}

fn store_error(error: impl std::fmt::Display) -> AuthError {
    AuthError::CredentialStoreError(error.to_string())
}

#[async_trait]
impl CredentialStore for Kept {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        if let Some(now) = lock(&self.now).clone() {
            return Ok(Some(now));
        }
        let saved = self.read().map_err(store_error)?;
        let Some(saved) = saved else { return Ok(None) };
        serde_json::from_value(saved["credentials"].clone()).map(Some).map_err(store_error)
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let mut saved = json!(credentials);
        let token = &mut saved["token_response"];
        if token["refresh_token"].is_string() {
            // At the next start it counts as over, and is renewed.
            token["access_token"] = json!("");
            token["expires_in"] = json!(0);
        }
        *lock(&self.now) = Some(credentials);
        let text = json!({ "credentials": saved, "secret": self.secret }).to_string();
        self.keys.keep(&self.name, &text).map_err(store_error)
    }

    async fn clear(&self) -> Result<(), AuthError> {
        *lock(&self.now) = None;
        self.keys.keep(&self.name, "").map_err(store_error)
    }
}

/// The sign-in from before, which renews itself. `None` when there is none.
pub async fn known(
    server: &Server,
    url: &str,
    place: &Place,
) -> Result<Option<AuthorizationManager>, Trouble> {
    let kept = Kept::of(server, &place.keys);
    let Some(saved) = kept.read()? else { return Ok(None) };
    let secret = saved["secret"].as_str().map(String::from);
    let mut manager = AuthorizationManager::new(url).await.map_err(problem)?;
    manager.set_credential_store(Kept { secret: secret.clone(), ..kept });
    if !manager.initialize_from_store().await.map_err(problem)? {
        return Err(Trouble::SignIn(None));
    }
    if let Some(secret) = secret {
        let id = saved["credentials"]["client_id"].as_str().unwrap_or_default();
        let client = OAuthClientConfig::new(id, url).with_client_secret(secret);
        manager.configure_client(client).map_err(problem)?;
    }
    Ok(Some(manager))
}

/// Opens the page of the server in the person's web browser, and waits until they have signed in there.
pub async fn sign_in(
    server: &Server,
    challenge: Option<String>,
    place: &Place,
    tell: &TellPage,
) -> Result<(), Trouble> {
    let Way::Address { url, client, .. } = &server.way else { return Ok(()) };
    let url = url.filled(&place.keys)?;
    let visit = Visit::expect().map_err(Trouble::from)?;
    let back = visit.address("127.0.0.1", "/callback");

    let mut manager = AuthorizationManager::new(url.as_str()).await.map_err(problem)?;
    let found = manager.resolve_metadata_from_challenge(challenge.as_deref()).await;
    let metadata = found.map_err(problem)?.metadata;
    let reads_about_us = metadata.additional_fields.get("client_id_metadata_document_supported")
        == Some(&json!(true));
    let can_register = metadata.registration_endpoint.is_some();
    if let Some(place) = &metadata.registration_endpoint {
        check_place(place, &url)?;
    }
    manager.set_metadata(metadata);

    let mut kept = Kept::of(server, &place.keys);
    let mut request = AuthorizationRequest::new(back.clone()).with_client_name("SalmOS");
    if let Some(client) = client {
        request = request.with_preregistered_client(client.filled(&place.keys)?);
    } else if reads_about_us {
        request = request.with_client_metadata_url(ABOUT_SALMOS);
    } else if can_register {
        let scopes = manager.select_scopes(None, &[]);
        let scopes: Vec<&str> = scopes.iter().map(String::as_str).collect();
        let client = manager.register_client("SalmOS", &back, &scopes).await.map_err(problem)?;
        request = request.with_preregistered_client(client.client_id);
        if let Some(secret) = client.client_secret {
            request = request.with_client_secret(&secret);
            kept.secret = Some(secret);
        }
    } else {
        place.change(&server.id, Server::ask_for_client)?;
        return Err(Trouble::Other(
            tr("it lets only programs in that it knows. Make a client on its page, and enter its id here")
                .into(),
        ));
    }
    manager.set_credential_store(kept);
    let session = AuthorizationSession::new(manager, request).await;
    let session = session.map_err(|(_, error)| problem(error))?;

    let page = session.get_authorization_url().to_string();
    check_place(&page, &url)?;
    show_page(&page, &*place.open, tell);
    let state = url::Url::parse(&page).ok();
    let state = state.as_ref().and_then(|page| {
        page.query_pairs().find(|(name, _)| name == "state").map(|(_, value)| value.into_owned())
    });
    let (sender, answer) = oneshot::channel();
    // This takes as long as the person does, and SalmOS may end in the meantime.
    thread::spawn(move || sender.send(visit.wait(&state.unwrap_or_default())));
    let answer = answer.await.map_err(|error| Trouble::Other(error.to_string()))??;
    // A program in the background gets the code out of it, with who gave it.
    session.handle_callback_url(answer.as_str()).await.map_err(problem)?;
    Ok(())
}

/// A server says where to sign in. That must not be a program on this computer, such as `file:` or `ssh:` would open,
/// nor something in the person's network that the server itself could not reach.
fn check_place(place: &str, server: &str) -> Result<(), Trouble> {
    let may_be_near = is_near(server);
    let is_web = place.starts_with("https://") || (may_be_near && place.starts_with("http://"));
    if is_web && (may_be_near || !is_near(place)) {
        return Ok(());
    }
    Err(Trouble::Other(tr_with(
        "the sign-in failed: {error}",
        &[("error", &format!("the server sends you to {place}"))],
    )))
}

fn problem(error: AuthError) -> Trouble {
    match error {
        AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_) => {
            Trouble::SignIn(None)
        }
        error => Trouble::Other(tr_with("the sign-in failed: {error}", &[("error", &error)])),
    }
}
