//! What the Usage window shows. Pure functions of the report.

use os_core::{
    ButtonKind, ChartKind, IconName, Period, SystemInfo, TextAlign, TextStyle, Tone, UiNode, Used,
    tr, tr_with,
};

use crate::apps::widgets::{button, dim, page, row, scroll, section, spaced, text};
use crate::desktop::DESKTOP_ID;

pub fn window(
    system: &SystemInfo,
    period: &Period,
    is_month: bool,
    chosen: Option<&str>,
) -> UiNode {
    let report = &system.usage;
    if report.month.total.calls == 0 {
        return page(tr("Usage"), 720, 600, vec![limits_button_row(vec![]), nothing_yet(system)]);
    }
    let budget = &system.settings.budget;
    let mut parts = Vec::new();
    parts.extend(warning(system));
    let limits = vec![
        spent(tr("Today"), &report.today, budget.daily_usd),
        spent(tr("This month"), &report.month, budget.monthly_usd),
    ];
    parts.push(UiNode::Grid { cols: 2, gap: Some(32), children: limits, least: None });
    parts.extend(details(system, period, is_month, chosen));

    let selected = chosen.filter(|id| period.windows.iter().any(|(window, _)| window == id));
    let stop = match selected {
        Some(id) => {
            tr_with("Stop the agent's work in {place}", &[("place", &name_of(system, id).1)])
        }
        None => tr("Choose a window below to stop the agent's work there").into(),
    };
    let (icon, tip) = match system.work.paused {
        Some(_) => (IconName::Play, tr("Let the agent go on")),
        None => (IconName::Pause, tr("Pause the agent")),
    };
    let can_pause = system.agent.is_some() || system.work.paused.is_some();
    let toolbar = limits_button_row(vec![
        UiNode::icon_button("pause", icon, tip, can_pause),
        UiNode::icon_button("stop", IconName::Stop, &stop, selected.is_some()),
        UiNode::Text {
            content: String::new(),
            style: TextStyle::Normal,
            align: TextAlign::Right,
            tone: Tone::Neutral,
        },
        UiNode::Select {
            id: "period".into(),
            options: vec![tr("Today").into(), tr("This month").into()],
            selected_index: usize::from(is_month),
        },
    ]);
    let children = vec![toolbar, scroll("page", vec![spaced(22, parts)]), dim(footnote(report))];
    page(tr("Usage"), 720, 600, children)
}

fn limits_button_row(mut children: Vec<UiNode>) -> UiNode {
    if children.is_empty() {
        children.push(UiNode::Text {
            content: String::new(),
            style: TextStyle::Normal,
            align: TextAlign::Right,
            tone: Tone::Neutral,
        });
    }
    children.push(UiNode::icon_button("limits", IconName::Gear, tr("Models and limits"), true));
    row(children)
}

fn nothing_yet(system: &SystemInfo) -> UiNode {
    let mut parts = vec![
        text(tr("Nothing used yet"), TextStyle::Heading),
        text(
            tr(
                "When you ask the agent something, this window shows what it probably cost, how much \
             of your limit is left, and which window it was for.",
            ),
            TextStyle::Normal,
        ),
    ];
    if system.agent.is_none() {
        let choose = UiNode::button("limits", tr("Choose who answers"), ButtonKind::Primary);
        parts.push(row(vec![choose]));
    }
    scroll("page", vec![spaced(14, parts)])
}

/// Says that a limit is near or reached, and what follows from that.
fn warning(system: &SystemInfo) -> Option<UiNode> {
    let (budget, report) = (&system.settings.budget, &system.usage);
    let [today, month] = budget.used(report);
    let which = if month >= today { tr("This month's limit") } else { tr("Today's limit") };
    let error = |words: String| text(words, TextStyle::Error);
    if budget.is_used_up(report) {
        let until = if month >= 1.0 { tr("next month") } else { tr("tomorrow") };
        let which = if month >= 1.0 { tr("This month's limit") } else { which };
        let words = tr_with(
            "{which} is reached, so the agent waits until {until}.",
            &[("which", &which), ("until", &until)],
        );
        return Some(row(vec![error(words), button("go_on", tr("Go on today anyway"), true)]));
    }
    if today.max(month) >= 1.0 {
        return Some(error(tr_with(
            "{which} is reached. The agent goes on today anyway.",
            &[("which", &which)],
        )));
    }
    if !budget.is_low(report) {
        return None;
    }
    let percent = today.max(month) * 100.0;
    let saves = if budget.save { tr(", so background work uses the small model") } else { "" };
    Some(error(tr_with(
        "{which} is {percent} % used{saves}.",
        &[("which", &which), ("percent", &format!("{percent:.0}")), ("saves", &saves)],
    )))
}

/// A period with its limit.
fn spent(name: &str, period: &Period, limit: f64) -> UiNode {
    let limit_words = if limit > 0.0 {
        tr_with("of ${limit}", &[("limit", &format!("{limit:.2}"))])
    } else {
        tr("no limit").into()
    };
    let limit_words = UiNode::Text {
        content: limit_words,
        style: TextStyle::Dim,
        align: TextAlign::Right,
        tone: Tone::Neutral,
    };
    let amount = match money(&period.total) {
        unknown if unknown == "?" => tr("Price unknown").into(),
        amount => amount,
    };
    let mut parts = vec![row(vec![dim(name), limit_words]), text(amount, TextStyle::Heading)];
    if limit > 0.0 {
        let value = period.total.cost_usd.min(limit) as f32;
        parts.push(UiNode::Progress { value, max: limit as f32, tone: Tone::Neutral });
    }
    spaced(6, parts)
}

fn details(
    system: &SystemInfo,
    period: &Period,
    is_month: bool,
    chosen: Option<&str>,
) -> Vec<UiNode> {
    let Used { calls, input_tokens, cached_tokens, output_tokens, .. } = period.total;
    let first = usize::from(is_month);
    // Every second label, because there is no space for all of them.
    let label = |part: usize| {
        if part.is_multiple_of(2) { (part + first).to_string() } else { String::new() }
    };
    let chart = UiNode::Chart {
        kind: ChartKind::Bars,
        values: period.parts.clone(),
        labels: (0..period.parts.len()).map(label).collect(),
        max: None,
        limit: None,
        id: String::new(),
        series: Vec::new(),
        tone: Tone::Neutral,
        h: None,
    };
    let title =
        if is_month { tr("Spent each day this month") } else { tr("Spent each hour today") };
    let cached = (cached_tokens * 100).checked_div(input_tokens).unwrap_or_default();
    let number = |name, value: String| spaced(2, vec![dim(name), text(value, TextStyle::Heading)]);
    let numbers = vec![
        number(tr("Questions"), calls.to_string()),
        number(tr("Tokens in"), short(input_tokens)),
        number(tr("Tokens out"), short(output_tokens)),
        number(tr("From the cache"), format!("{cached} %")),
    ];

    let window_row = |(id, used): &(String, Used)| {
        let tokens = short(used.input_tokens + used.output_tokens);
        vec![name_of(system, id).1, used.calls.to_string(), tokens, money(used)]
    };
    let windows = UiNode::Table {
        selected: None,
        drops: Vec::new(),
        gives: Vec::new(),
        id: "window".into(),
        headers: [tr("Window"), tr("Questions"), tr("Tokens"), tr("Spent")]
            .map(String::from)
            .to_vec(),
        rows: period.windows.iter().map(window_row).collect(),
        icons: period.windows.iter().map(|(id, _)| name_of(system, id).0).collect(),
        selected_index: period.windows.iter().position(|(id, _)| Some(id.as_str()) == chosen),
        tones: Vec::new(),
        tone_column: None,
    };
    let model_row = |(name, used): &(String, Used)| {
        let [half, most, nearly_all] = used.latency_ms.map(seconds);
        vec![name.clone(), used.calls.to_string(), half, most, nearly_all, money(used)]
    };
    let headers =
        [tr("Model"), tr("Questions"), tr("Half in"), tr("95 % in"), tr("99 % in"), tr("Spent")];
    let models = UiNode::Table {
        selected: None,
        drops: Vec::new(),
        gives: Vec::new(),
        id: "model".into(),
        headers: headers.map(String::from).to_vec(),
        rows: period.models.iter().map(model_row).collect(),
        icons: Vec::new(),
        selected_index: None,
        tones: Vec::new(),
        tone_column: None,
    };
    let mut parts = Vec::new();
    // A server of one's own never costs anything.
    if period.total.cost_usd > 0.0 {
        parts.push(section(title, vec![chart]));
    }
    parts.extend([
        UiNode::Grid { cols: 4, gap: Some(32), children: numbers, least: None },
        section(tr("By window"), vec![windows]),
        section(tr("By model"), vec![models]),
    ]);
    parts
}

/// The picture and the title of a window that may be closed already.
fn name_of(system: &SystemInfo, id: &str) -> (IconName, String) {
    if id == DESKTOP_ID {
        return (IconName::Computer, tr("The whole desktop").into());
    }
    if let Some(window) = system.windows.iter().find(|window| window.id == id) {
        return (window.icon, window.title.clone());
    }
    // The second window of `notes` is `notes-2`.
    let is_of =
        |app: &str| id.strip_prefix(app).is_some_and(|it| it.is_empty() || it.starts_with('-'));
    match system.apps.iter().find(|app| is_of(&app.id)) {
        Some(app) => (app.icon, app.title.clone()),
        None => (IconName::File, id.into()),
    }
}

/// What a price list can't say is never shown as nothing.
fn footnote(report: &os_core::UsageReport) -> String {
    let unknown = report.month.models.iter().filter(|(_, used)| used.unpriced > 0);
    let unknown: Vec<_> = unknown.map(|(name, _)| name.as_str()).collect();
    let estimate = tr("All amounts are estimated from public prices");
    if unknown.is_empty() {
        return estimate.into();
    }
    let unpriced = tr_with(
        "Some answers of {models} have no known price: ?",
        &[("models", &unknown.join(", "))],
    );
    format!("{estimate}. {unpriced}")
}

pub(in crate::apps) fn money(used: &Used) -> String {
    let cost = match used.cost_usd {
        cost if cost > 0.0 && cost < 0.01 => "<$0.01".into(),
        cost => format!("${cost:.2}"),
    };
    match used.unpriced {
        0 => cost,
        unpriced if unpriced == used.calls => "?".into(),
        _ => format!("{cost} + ?"),
    }
}

pub(in crate::apps) fn short(tokens: u64) -> String {
    match tokens {
        0..1000 => tokens.to_string(),
        1000..1_000_000 => format!("{} k", tokens / 1000),
        _ => format!("{:.1} M", tokens as f64 / 1e6),
    }
}

fn seconds(ms: u64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0)
}
