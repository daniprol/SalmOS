use hayro::hayro_syntax::Pdf;
use os_core::document::markdown::read_line;
use os_core::{Line, Seen};

use super::*;

fn seen(text: &str) -> Seen {
    let lines: Vec<Line> = text.lines().map(Line::from).collect();
    let (kinds, colors) = lines.iter().map(|line| read_line(&line.text)).unzip();
    Seen { total: lines.len(), lines, kinds, colors, ..Seen::default() }
}

fn pages_of(bytes: Vec<u8>) -> usize {
    Pdf::new(bytes).unwrap().pages().len()
}

const LETTER: &str = "# Plan for 2027\n\nA **bold** word, an *italic* one, ~~gone~~ and `code`.\n\n\
    ## Next\n\n- milk\n- [our page](https://example.com/plan)\n1. first\n> What she said\n\n→ שלום 中 👋\n";

#[test]
fn a_document_becomes_a_pdf_with_as_many_pages_as_it_needs() {
    for paper in [Paper::A4, Paper::Letter] {
        assert_eq!(pages_of(print(&seen(LETTER), paper).unwrap()), 1);
        let long = pages_of(print(&seen(&LETTER.repeat(30)), paper).unwrap());
        assert!((9..=12).contains(&long), "{long}");
        assert_eq!(pages_of(print(&Seen::default(), paper).unwrap()), 1, "an empty document");
    }
}

#[test]
fn no_page_is_empty() {
    let theme = theme();
    for count in 1..60 {
        let text = format!("{}\n\n\n", "a line\n\n".repeat(count));
        let pages = pages::pages(&seen(&text), &theme, 600, 500);
        let has_words = |line: usize| line.is_multiple_of(2) && line < count * 2;
        let is_blank = |page: &Vec<DocumentRow>| !page.iter().any(|row| has_words(row.line));
        assert!(!pages.iter().any(is_blank), "{count} lines");
    }
}

#[test]
fn the_same_document_becomes_the_same_file() {
    let print = || print(&seen(LETTER), Paper::A4).unwrap();
    assert_eq!(print(), print());
}

#[test]
fn links_lead_to_addresses_on_the_web_and_nowhere_else() {
    let link = |line: &str| {
        let (_, marks) = read_line(line);
        let mark = marks.iter().find(|mark| mark.look == MarkLook::Link)?;
        let text: String = line.chars().skip(mark.from).take(mark.to - mark.from).collect();
        address(&text, &[mark.look], line, mark.to)
    };
    assert_eq!(link("see [this](https://a.example/b)!").unwrap(), "https://a.example/b");
    assert_eq!(link("see https://a.example/b"), Some("https://a.example/b".into()));
    for line in ["[this](file:///etc/passwd)", "[this](javascript:x)", "[this](other.md)"] {
        assert_eq!(link(line), None, "{line}");
    }
}

#[test]
fn smaller_titles_are_below_larger_ones() {
    let seen = seen("# A\n## B\n### C\n## D\n# E\n");
    let theme = theme();
    let titles = titles(&seen, &pages::pages(&seen, &theme, 600, 900));
    let texts: Vec<&str> = titles.iter().map(|(_, text, _)| &**text).collect();
    assert_eq!(texts, ["A", "B", "C", "D", "E"]);
    assert_eq!(nodes(&titles).len(), 2);
}

#[test]
fn the_paper_is_that_of_the_country() {
    let papers = ["en-US", "en_CA.UTF-8", "es-ES", "gl", ""].map(Paper::usual_in);
    assert_eq!(papers, [Paper::Letter, Paper::Letter, Paper::A4, Paper::A4, Paper::A4]);
}
