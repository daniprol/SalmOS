//! What SalmOS can do at GitHub. The key of the person says to which repositories it may go.

use os_core::{Service, SignIn, to_translate};

use super::tool;

pub fn github() -> Service {
    // The key itself says what it may do, so there are no scopes.
    let reads = |name, arguments, about| tool("github", name, arguments, about, true, "");
    let changes = |name, arguments, about| tool("github", name, arguments, about, false, "");
    Service {
        id: "github".into(),
        name: "GitHub".into(),
        about: to_translate("Your repositories, issues and pull requests").into(),
        address: "https://api.githubcopilot.com/mcp/".into(),
        sign_in: SignIn::Key {
            page: "github.com/settings/personal-access-tokens/new".into(),
            advice: to_translate(
                "Choose only the repositories that you need, and only the right to read. For more, \
                     add the right to write issues or pull requests.",
            )
            .into(),
            try_with: "get_me".into(),
        },
        headers: vec![("X-MCP-Toolsets".into(), "default,actions".into())],
        in_header: vec!["owner".into(), "repo".into()],
        tools: vec![
            reads("get_me", "", to_translate("Who you are on GitHub")),
            reads(
                "search_pull_requests",
                "query, sort?: created|updated|comments, order?: asc|desc, perPage?, page?",
                to_translate(
                    "Finds pull requests, such as `is:open author:@me` or `is:open review-requested:@me`",
                ),
            ),
            reads(
                "search_issues",
                "query, sort?: created|updated|comments, order?: asc|desc, perPage?, page?",
                to_translate("Finds issues, such as `is:open assignee:@me`"),
            ),
            reads(
                "search_repositories",
                "query, perPage?, page?",
                to_translate("Finds repositories"),
            ),
            reads("search_code", "query, perPage?, page?", to_translate("Finds code")),
            reads(
                "list_pull_requests",
                "owner, repo, state?: open|closed|all, sort?: created|updated, direction?: asc|desc, \
                 perPage?, page?",
                to_translate("The pull requests of a repository"),
            ),
            reads(
                "pull_request_read",
                "owner, repo, pullNumber, method: get|get_diff|get_status|get_files|get_commits|\
                 get_review_comments|get_reviews|get_comments|get_check_runs, perPage?, page?",
                to_translate("One pull request: its text, changes, checks, reviews or comments"),
            ),
            reads(
                "list_issues",
                "owner, repo, state?: OPEN|CLOSED, labels?: [text], orderBy?: \
                 CREATED_AT|UPDATED_AT|COMMENTS, direction?: ASC|DESC, perPage?, after?",
                to_translate("The issues of a repository"),
            ),
            reads(
                "issue_read",
                "owner, repo, issue_number, method: get|get_comments|get_labels|get_sub_issues, \
                 perPage?, page?",
                to_translate("One issue: its text or its comments"),
            ),
            reads(
                "get_file_contents",
                "owner, repo, path?, ref?",
                "A file or folder of a repository",
            ),
            reads(
                "list_branches",
                "owner, repo, perPage?, page?",
                to_translate("The branches of a repository"),
            ),
            reads(
                "list_commits",
                "owner, repo, sha?, path?, author?, since?, until?, perPage?, page?",
                to_translate("The commits of a branch"),
            ),
            reads(
                "get_commit",
                "owner, repo, sha, detail?: none|stats|full_patch",
                to_translate("One commit and what it changed"),
            ),
            reads(
                "list_releases",
                "owner, repo, perPage?, page?",
                to_translate("The releases of a repository"),
            ),
            reads(
                "actions_list",
                "owner, repo, method: list_workflows|list_workflow_runs|list_workflow_jobs, \
                 resource_id?, perPage?, page?",
                to_translate(
                    "The runs of GitHub Actions. `resource_id` is a workflow, or a run for its jobs",
                ),
            ),
            reads(
                "get_job_logs",
                "owner, repo, job_id? or run_id? with failed_only: true, return_content: true, \
                 tail_lines?",
                to_translate("What a job of GitHub Actions printed"),
            ),
            changes(
                "add_issue_comment",
                "owner, repo, issue_number, body",
                to_translate("Writes a comment on an issue or a pull request"),
            ),
            changes(
                "issue_write",
                "owner, repo, method: create|update, issue_number?, title?, body?, labels?: [text], \
                 assignees?: [text], state?: open|closed, state_reason?: \
                 completed|not_planned|duplicate",
                "Makes, changes or closes an issue",
            ),
            changes(
                "create_pull_request",
                "owner, repo, title, head, base, body?, draft?: true|false",
                to_translate("Makes a pull request from a branch"),
            ),
            changes(
                "update_pull_request",
                "owner, repo, pullNumber, title?, body?, state?: open|closed, base?, draft?: \
                 true|false, reviewers?: [text]",
                to_translate("Changes or closes a pull request"),
            ),
            changes(
                "pull_request_review_write",
                "owner, repo, pullNumber, method: create, event: APPROVE|REQUEST_CHANGES|COMMENT, body?",
                to_translate("Reviews a pull request"),
            ),
            changes(
                "merge_pull_request",
                "owner, repo, pullNumber, merge_method?: merge|squash|rebase, commit_title?, \
                 commit_message?, expectedHeadSha?",
                to_translate("Merges a pull request"),
            ),
        ],
    }
}
