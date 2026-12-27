//! Styles in a Markdown file. In the texts here `[` and `|` are the two ends of what is selected.

use super::markdown::read_line;
use super::*;

/// Gives a style to a text, and shows the text and the selection afterwards.
fn after(text: &str, style: Style) -> String {
    let plain = text.replace(['[', '|'], "");
    let spot = |sign: char| {
        let before = &text[..text.find(sign)?];
        let before = before.replace(['[', '|'], "");
        let letter = before.rsplit('\n').next()?.chars().count();
        Some(Spot { line: before.matches('\n').count(), letter })
    };
    let to = spot('|').unwrap();
    let selection = Selection { from: spot('[').unwrap_or(to), to };
    let mut lines = lines_of(&plain);
    let kinds: Vec<LineKind> = lines.iter().map(|line| read_line(&line.text).0).collect();
    let page = Page { lines: &lines.clone(), kinds: &kinds, first: 0 };
    let (step, selection) = page.style(selection, &style).unwrap();
    if let Some(step) = step {
        step.apply(&mut lines).unwrap();
    }
    let signs = [(selection.to, '|'), (selection.from, '[')];
    for (spot, sign) in &signs[..if selection.is_empty() { 1 } else { 2 }] {
        let mut text: Vec<char> = lines[spot.line].text.chars().collect();
        text.insert(spot.letter, *sign);
        lines[spot.line].text = text.into_iter().collect();
    }
    text_of(&lines)
}

fn look(look: MarkLook) -> Style {
    Style { look: Some(look), ..Style::default() }
}

fn bold(text: &str) -> String {
    after(text, look(MarkLook::Bold))
}

fn italic(text: &str) -> String {
    after(text, look(MarkLook::Italic))
}

fn kind(text: &str, kind: LineKind) -> String {
    after(text, Style { kind: Some(kind), ..Style::default() })
}

#[test]
fn a_style_goes_around_words_and_away_again() {
    assert_eq!(bold("a [ñu| c"), "a **[ñu|** c");
    assert_eq!(bold("a **[ñu|** c"), "a [ñu| c");
    assert_eq!(italic("a **[b|** c"), "a ***[b|*** c", "bold stays");
    assert_eq!(bold("a[ b |c"), "a[ **b** |c", "spaces stay outside");
}

#[test]
fn a_style_can_end_in_the_middle_of_another() {
    assert_eq!(bold("**one [two| three**"), "**one** [two| **three**");
    assert_eq!(bold("**one** [two| **three**"), "**one [two| three**");
    assert_eq!(italic("**one [two** three|"), "**one *[two*** *three|*");
    assert_eq!(after("a [b *c* d| e", look(MarkLook::Code)), "a `[b` *`c`* `d|` e");
}

#[test]
fn without_a_selection_it_is_for_the_word_or_for_what_comes_next() {
    assert_eq!(bold("some wo|rds"), "some **wo|rds**");
    assert_eq!(bold("some **wo|rds**"), "some wo|rds");
    assert_eq!(bold("a |"), "a **|**");
    assert_eq!(bold("a **|**"), "a |");
    assert_eq!(bold("a **b|** c"), "a **b**| c", "and the next words are plain");
    assert_eq!(italic("a **|**"), "a ***|***");
}

#[test]
fn a_style_for_several_lines_leaves_out_empty_ones_and_code() {
    assert_eq!(bold("- o[ne\n\n# two\nthr|ee"), "- o**[ne**\n\n# **two**\n**thr|**ee");
    assert_eq!(bold("- o**[ne**\n\n# **two**\n**thr|**ee"), "- o[ne\n\n# two\nthr|ee");
}

#[test]
fn links_stay_whole() {
    let link = |text: &str, from: usize, to: usize| {
        let lines = lines_of(text);
        let page = Page { lines: &lines, kinds: &[LineKind::Plain], first: 0 };
        let spot = |letter| Spot { line: 0, letter };
        let selection = Selection { from: spot(from), to: spot(to) };
        let (step, _) = page.style(selection, &look(MarkLook::Bold)).unwrap();
        let Some(Step::Lines { new, .. }) = step else { return text.to_string() };
        text_of(&new)
    };
    assert_eq!(link("see [the page](a.b) now", 0, 23), "**see [the page](a.b) now**");
    assert_eq!(link("see [the page](a.b) now", 0, 8), "**see** [**the** page](a.b) now");
}

#[test]
fn whatever_is_written_is_read_the_same_again() {
    let looks = [MarkLook::Bold, MarkLook::Italic, MarkLook::Struck, MarkLook::Code];
    let mut wrong = Vec::new();
    for first in looks {
        for second in looks {
            for (from, to) in [(0, 3), (2, 7), (4, 5), (4, 11), (0, 11)] {
                for (start, end) in [(0, 5), (4, 7), (2, 11), (6, 7)] {
                    let text = "one t wo ab";
                    let (text, moved) = signs::styled(text, (from, to), first, true);
                    let (start, end) = (moved(start), moved(end - 1) + 1);
                    let (text, moved) = signs::styled(&text, (start, end), second, true);
                    if !signs::has(&text, moved(start), moved(end - 1) + 1, second) {
                        wrong.push(text);
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_line_becomes_a_title_or_a_part_of_a_list() {
    assert_eq!(kind("so|me", LineKind::Heading(2)), "## so|me");
    assert_eq!(kind("# so|me", LineKind::Heading(2)), "## so|me");
    assert_eq!(kind("## so|me", LineKind::Heading(2)), "so|me");
    assert_eq!(kind("|", LineKind::Bullet), "- |");
    assert_eq!(kind("[a\n\nb|", LineKind::Bullet), "- [a\n\n- b|");
    assert_eq!(kind("1. x\n[a\n  - b|", LineKind::Numbered), "1. x\n2. [a\n  3. b|");
    assert_eq!(kind("  - a|", LineKind::Plain), "a|");
}

#[test]
fn a_button_knows_the_style_at_the_caret() {
    let here = |text: &str, from, to| {
        let lines = lines_of(text);
        let kinds: Vec<LineKind> = lines.iter().map(|line| read_line(&line.text).0).collect();
        let spot = |letter| Spot { line: 0, letter };
        let selection = Selection { from: spot(from), to: spot(to) };
        let here = Page { lines: &lines, kinds: &kinds, first: 0 }.style_here(selection);
        (here.kind, here.looks)
    };
    assert_eq!(here("# a **b *c*** d", 0, 0), (LineKind::Heading(1), vec![]));
    assert_eq!(here("a **b *c*** d", 7, 8).1, [MarkLook::Bold, MarkLook::Italic]);
    assert_eq!(here("a **b *c*** d", 4, 8).1, [MarkLook::Bold]);
    assert_eq!(here("a **b *c*** d", 0, 8).1, []);
    assert_eq!(here("a ****", 4, 4).1, [MarkLook::Bold]);
    assert_eq!(here("a **b** c", 5, 5).1, [MarkLook::Bold]);
    assert_eq!(here("a **b** c", 7, 7).1, []);
}
