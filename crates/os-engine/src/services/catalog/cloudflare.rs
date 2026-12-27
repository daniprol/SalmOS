//! What SalmOS can see at Cloudflare. It has nothing that changes something there.
//!
//! Without `codemode=false` the server has only tools that run code of the caller, and nobody can say of such
//! code whether it only reads. With it there is one tool for each question to Cloudflare's API.

use os_core::{Service, SignIn, to_translate};

use super::tool;

pub fn cloudflare() -> Service {
    // The key itself says what it may do, so there are no scopes.
    let reads = |name, arguments, about| tool("cloudflare", name, arguments, about, true, "");
    Service {
        id: "cloudflare".into(),
        name: "Cloudflare".into(),
        about: to_translate("Your Workers, their errors, databases and storage").into(),
        address: "https://mcp.cloudflare.com/mcp?codemode=false".into(),
        sign_in: SignIn::Key {
            page: "dash.cloudflare.com/profile/api-tokens".into(),
            advice: to_translate(
                "Choose the right to read Account Settings, Workers Scripts, Workers Observability, D1 and \
                 Workers R2 Storage. Cloudflare counts requests and shows logs only with the right to edit \
                 Workers Observability.",
            )
            .into(),
            try_with: "whoami".into(),
        },
        headers: Vec::new(),
        in_header: Vec::new(),
        tools: vec![
            reads("whoami", "", to_translate("Who you are at Cloudflare")),
            reads("accounts_list", "query?: { name?, page?, per_page? }", to_translate("Your accounts")),
            reads(
                "workers_list",
                "path: { account_id }, query?: { order_by?: deployed_on|updated_on|created_on|name, \
                 order?: asc|desc, page?, per_page? }",
                to_translate("The Workers of an account"),
            ),
            reads(
                "workers_deployments_list",
                "path: { account_id, script_name }, query?: { page?, per_page? }",
                to_translate("When a Worker was deployed, and by whom"),
            ),
            // Cloudflare keeps the result of a query, except with `dry`.
            reads(
                "o11y_telemetry_query",
                "path: { account_id }, body: { queryId: any text, dry: true, view: \
                 events|calculations|invocations, timeframe: { from, to } in Unix milliseconds and at most \
                 7 days, limit?, chart?: true|false, granularity?, parameters: { filters?: [{ key, \
                 operation: eq|neq|gt|gte|lt|lte|includes|exists, type: string|number|boolean, value? }], \
                 calculations?: [{ operator: count|avg|sum|median|p99, key?, keyType?, alias? }], groupBys?: \
                 [{ type, value }], needle?: { value } } }. Keys are such as $metadata.service, \
                 $metadata.type (cf-worker-event is one request), $metadata.error, $workers.outcome and \
                 $workers.wallTimeMs",
                to_translate("Counts the requests of Workers, and searches their logs"),
            ),
            reads(
                "o11y_issues_list",
                "path: { account_id }, query?: { status?: active|resolved|ignored, service?, search?, \
                 orderBy?: count|lastObserved|firstObserved, order?: asc|desc, page?, perPage? }",
                to_translate("The errors of Workers, the same ones together"),
            ),
            reads(
                "o11y_issues_occurrences",
                "path: { account_id, issueId }, query?: { per_page?, cursor? }",
                to_translate("When and where an error happened"),
            ),
            reads(
                "d1_list",
                "path: { account_id }, query?: { name?, page?, per_page? }",
                to_translate("The databases of an account, with their sizes"),
            ),
            reads(
                "d1_insights_databases",
                "path: { account_id }, query?: { since?, until?, order_by?: \
                 rows_read|rows_written|queries, limit? }",
                to_translate("How much each database is used"),
            ),
            reads(
                "d1_insights_queries",
                "path: { account_id }, query?: { database_id?, since?, until?, order_by?: \
                 rows_read|duration|executions, limit? }",
                to_translate("Which queries read the most from the databases"),
            ),
            reads(
                "r2_buckets_list",
                "path: { account_id }, query?: { name_contains?, cursor?, per_page? }, headers?: { \
                 cf-r2-jurisdiction?: default|eu|us }",
                to_translate("The buckets of an account"),
            ),
            reads(
                "r2_buckets_metrics_list",
                "path: { account_id }",
                to_translate("How much is stored in all buckets together"),
            ),
        ],
    }
}
