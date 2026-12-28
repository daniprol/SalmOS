//! Well-known servers, so that nobody has to look for their addresses. Each address was checked in the public list,
//! which knows who owns the name of the publisher. SalmOS doesn't know their tools, so they are like any server
//! that a person adds.

use os_core::{IconName, to_translate};
use serde_json::{Value, json};

pub struct WellKnown {
    pub name: &'static str,
    /// For people, translated.
    pub about: &'static str,
    pub icon: IconName,
    /// The address, or the command of a program.
    pub place: &'static str,
}

const fn server(
    name: &'static str,
    about: &'static str,
    icon: IconName,
    place: &'static str,
) -> WellKnown {
    WellKnown { name, about, icon, place }
}

/// The first ones are for most people.
pub const WELL_KNOWN: [WellKnown; 23] = [
    server(
        "Notion",
        to_translate("Pages and databases"),
        IconName::Notes,
        "https://mcp.notion.com/mcp",
    ),
    server(
        "Linear",
        to_translate("Issues and projects"),
        IconName::Todo,
        "https://mcp.linear.app/mcp",
    ),
    server(
        "Sentry",
        to_translate("Errors of your apps"),
        IconName::Warning,
        "https://mcp.sentry.dev/mcp",
    ),
    server(
        "Stripe",
        to_translate("Payments and invoices"),
        IconName::Calculator,
        "https://mcp.stripe.com",
    ),
    server(
        "Hugging Face",
        to_translate("Models and datasets"),
        IconName::Shapes,
        "https://huggingface.co/mcp?login",
    ),
    server(
        "Airtable",
        to_translate("Tables and bases"),
        IconName::Table,
        "https://mcp.airtable.com/mcp",
    ),
    server(
        "Todoist",
        to_translate("Tasks and projects"),
        IconName::Check,
        "https://ai.todoist.net/mcp",
    ),
    server(
        "Atlassian",
        to_translate("Jira and Confluence"),
        IconName::Bullets,
        "https://mcp.atlassian.com/v2/mcp",
    ),
    server("Figma", to_translate("Designs"), IconName::Shapes, "https://mcp.figma.com/mcp"),
    server("Canva", to_translate("Designs"), IconName::Picture, "https://mcp.canva.com/mcp"),
    server(
        "Vercel",
        to_translate("Websites and their logs"),
        IconName::Globe,
        "https://mcp.vercel.com",
    ),
    server(
        "Supabase",
        to_translate("Databases and their logs"),
        IconName::Table,
        "https://mcp.supabase.com/mcp",
    ),
    server("Neon", to_translate("Databases"), IconName::Table, "https://mcp.neon.tech/mcp"),
    server(
        "GitLab",
        to_translate("Issues and merge requests"),
        IconName::Globe,
        "https://gitlab.com/api/v4/mcp",
    ),
    server(
        "Zapier",
        to_translate("Actions in thousands of other services"),
        IconName::Play,
        "https://mcp.zapier.com/api/v1/connect",
    ),
    server(
        "monday",
        to_translate("Boards and tasks"),
        IconName::Table,
        "https://mcp.monday.com/mcp",
    ),
    server("Webflow", to_translate("Websites"), IconName::Globe, "https://mcp.webflow.com/mcp"),
    server("Wix", to_translate("Websites"), IconName::Globe, "https://mcp.wix.com/mcp"),
    server(
        "PayPal",
        to_translate("Payments and invoices"),
        IconName::Calculator,
        "https://mcp.paypal.com/mcp",
    ),
    server(
        "Context7",
        to_translate("The docs of code libraries"),
        IconName::Contents,
        "https://mcp.context7.com/mcp",
    ),
    server(
        "Microsoft Learn",
        to_translate("The docs of Microsoft"),
        IconName::Contents,
        "https://learn.microsoft.com/api/mcp",
    ),
    server("Exa", to_translate("Web search"), IconName::Search, "https://mcp.exa.ai/mcp"),
    server(
        "Playwright",
        to_translate("A web browser for the agent"),
        IconName::Globe,
        "npx -y @playwright/mcp@latest",
    ),
];

impl WellKnown {
    /// The id that it gets in SalmOS, unless another server has it already.
    pub fn id(&self) -> String {
        self.name.to_lowercase().replace(' ', "_")
    }

    pub fn is_program(&self) -> bool {
        !self.place.starts_with("https://")
    }

    /// For [`os_core::Servers::add`], with the right name.
    pub fn config(&self) -> String {
        let how: Value = if self.is_program() {
            let mut words = self.place.split(' ');
            json!({ "command": words.next(), "args": words.collect::<Vec<_>>() })
        } else {
            json!({ "url": self.place })
        };
        json!({ "mcpServers": { self.name: how } }).to_string()
    }
}

/// The one that a server is, by its address or command.
pub fn at(place: &str) -> Option<&'static WellKnown> {
    WELL_KNOWN.iter().find(|it| it.place == place)
}

pub fn named(id: &str) -> Option<&'static WellKnown> {
    WELL_KNOWN.iter().find(|it| it.id() == id)
}
