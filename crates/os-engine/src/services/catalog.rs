//! The outside services that SalmOS knows, and what it lets anybody do there.
//!
//! This list is a decision about safety. A server also says which of its tools
//! only read, but that is only its own claim, so SalmOS never asks it. A tool that is not here can't be
//! used, also when the server gets a new one or changes the words about an old one.
//!
//! - `reads`: it changes nothing, and what it asks for is seen by nobody but the service. On when the
//!   person connects the service.
//! - `changes`: all the rest. Off until the person switches it on, and then each use asks.
//!
//! Left out on purpose: what gives others access or forwards mail (`create_filter`), what deletes for
//! ever, and what writes code without a pull request (`push_files`).
//!
//! The names and arguments are those of the official servers on 2026-12-25:
//! <https://github.com/github/github-mcp-server> and
//! <https://developers.google.com/workspace/guides/configure-mcp-servers>. Those of
//! <https://github.com/cloudflare/mcp> are from 2026-12-27.

mod cloudflare;
mod github;
mod google;

use os_core::{Service, ServiceTool};

pub fn catalog() -> Vec<Service> {
    vec![github::github(), google::calendar(), google::gmail(), cloudflare::cloudflare()]
}

fn tool(
    service: &str,
    name: &str,
    arguments: &str,
    about: &str,
    only_reads: bool,
    scope: &str,
) -> ServiceTool {
    let scope = match scope {
        "" => String::new(),
        scope => format!("https://www.googleapis.com/auth/{scope}"),
    };
    ServiceTool {
        id: format!("{service}.{name}"),
        about: about.into(),
        arguments: arguments.into(),
        only_reads,
        scope,
        said: None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use os_core::SignIn;

    use super::*;

    /// Whoever adds a tool that only reads has to write it here a second time, and think about it.
    #[test]
    fn these_tools_and_no_others_run_without_a_question() {
        let services = catalog();
        let tools = services.iter().flat_map(|service| &service.tools);
        let free: Vec<&str> = tools.filter(|it| it.only_reads).map(|it| it.id.as_str()).collect();
        assert_eq!(
            free,
            [
                "github.get_me",
                "github.search_pull_requests",
                "github.search_issues",
                "github.search_repositories",
                "github.search_code",
                "github.list_pull_requests",
                "github.pull_request_read",
                "github.list_issues",
                "github.issue_read",
                "github.get_file_contents",
                "github.list_branches",
                "github.list_commits",
                "github.get_commit",
                "github.list_releases",
                "github.actions_list",
                "github.get_job_logs",
                "google_calendar.list_events",
                "google_calendar.search_events",
                "google_calendar.get_event",
                "google_calendar.list_calendars",
                "google_calendar.suggest_time",
                "gmail.search_threads",
                "gmail.get_thread",
                "gmail.get_message",
                "gmail.list_labels",
                "gmail.list_drafts",
                "cloudflare.whoami",
                "cloudflare.accounts_list",
                "cloudflare.workers_list",
                "cloudflare.workers_deployments_list",
                "cloudflare.o11y_telemetry_query",
                "cloudflare.o11y_issues_list",
                "cloudflare.o11y_issues_occurrences",
                "cloudflare.d1_list",
                "cloudflare.d1_insights_databases",
                "cloudflare.d1_insights_queries",
                "cloudflare.r2_buckets_list",
                "cloudflare.r2_buckets_metrics_list",
            ]
        );
    }

    #[test]
    fn every_id_is_there_once_and_belongs_to_its_service() {
        let mut ids = BTreeSet::new();
        for service in catalog() {
            assert!(service.address.starts_with("https://"), "{}", service.id);
            for tool in &service.tools {
                assert!(tool.id.starts_with(&format!("{}.", service.id)), "{}", tool.id);
                assert!(ids.insert(tool.id.clone()), "{} is there twice", tool.id);
                let has_scopes = matches!(service.sign_in, SignIn::Browser(_));
                assert_eq!(has_scopes, !tool.scope.is_empty(), "{}", tool.id);
            }
        }
    }
}
