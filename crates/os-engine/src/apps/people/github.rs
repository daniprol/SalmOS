//! The person's account on GitHub: a part of the page `You`, and of the page Publish in the drawer.

use os_core::{ButtonKind, Circle, GitHubSignIn, TextStyle, UiNode, tr, tr_with};

use crate::apps::widgets::{button, dim, row, section, spaced, text};

/// `why` is what it is good for here.
pub fn view(circle: &Circle, why: &str) -> UiNode {
    let begin = |label: &str| UiNode::button("os.github:begin", label, ButtonKind::Primary);
    let cancel = || button("os.github:cancel", tr("Cancel"), true);
    let mut parts = match (&circle.sign_in, &circle.github) {
        (GitHubSignIn::Asking, _) => {
            vec![dim(tr("Asking GitHub for a code…")), row(vec![cancel()])]
        }
        (GitHubSignIn::Code { code, address }, _) => vec![
            dim(tr_with("Paste this code at {address}", &[("address", address)])),
            text(code, TextStyle::Heading),
            dim(tr(
                "It is copied already. Only type a code that you see here, never one from somebody else.",
            )),
            row(vec![cancel()]),
        ],
        (_, Some(login)) => vec![
            text(tr_with("You are {login} on GitHub", &[("login", login)]), TextStyle::Normal),
            row(vec![button("os.github:forget", tr("Disconnect"), true)]),
        ],
        (_, None) => vec![dim(why), row(vec![begin(tr("Sign in with GitHub"))])],
    };
    if let GitHubSignIn::Failed(problem) = &circle.sign_in {
        parts.push(text(problem, TextStyle::Error));
    }
    section("GitHub", vec![spaced(8, parts)])
}
