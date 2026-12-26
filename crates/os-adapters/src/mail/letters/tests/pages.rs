//! Letters that are web pages, as text.

use super::*;

fn page(html: &str) -> Vec<String> {
    outline(&letter("text/html", html).letter.parts)
}

#[test]
fn a_newsletter_reads_like_a_text() {
    let read = read(NEWSLETTER);
    assert_eq!(
        outline(&read.letter.parts),
        [
            "[Tienda Roja](https://tienda.example/?utm=1)",
            "# Hasta el 50 %",
            "Hola Ben,",
            "las rebajas empiezan *hoy*.",
            "# Botas",
            "Cómodas y calientes.",
            "# Gorros",
            "De lana.",
            "[Ver rebajas](https://tienda.example/rebajas)",
            "[Mujer](https://tienda.example/a) · [Hombre](https://tienda.example/b)",
            "Tienda Roja S.L., Calle Mayor 1\n28001 Madrid",
        ]
    );
    // The background, the logo, a boot and the one that only counts.
    assert_eq!(read.letter.outside_pictures, 4);
    assert!(read.letter.has_original && read.is_bulk && read.hint.is_none());
    assert!(read.start.starts_with("Tienda Roja Hasta el 50 % Hola Ben, las"), "{}", read.start);
    assert!(read.letter.warnings.is_empty(), "{:?}", read.letter.warnings);
}

#[test]
fn a_table_with_data_becomes_lines() {
    let parts = outline(&read(INVOICE).letter.parts);
    assert_eq!(
        parts,
        [
            "Guten Tag,",
            "anbei Ihre Rechnung.",
            "*Posten* · *Menge* · *Betrag*\nStrom · 210 kWh · 63,00 €\nGrundpreis · 1 · 9,90 €",
        ]
    );
}

#[test]
fn lists_code_and_lines() {
    let html = "<h2>Plan <b>B</b></h2><ul><li>One<ul><li>Deep</li></ul></li><li><p>Two</p><p>more</p></li>\
        </ul><ol start=3><li>Three<li>Four</ol><pre>let a = 1;\n  let b;</pre><hr><hr><p>End</p><hr>";
    assert_eq!(
        page(html),
        [
            "# Plan B",
            "• One",
            "  • Deep",
            "• Two\nmore",
            "3. Three",
            "4. Four",
            "`let a = 1;\n  let b;`",
            "---",
            "End",
        ]
    );
}

#[test]
fn what_is_hidden_is_not_read_out() {
    for html in [
        "<div style='display: NONE'>x</div>",
        "<span hidden>x</span>",
        "<div style='max-height:0;overflow:hidden'>x</div>",
        "<div style='font-size:0'>x<b>x</b></div>",
        "<p style='visibility:hidden'>x</p>",
        "<p style='opacity:0'>x</p>",
        "<style>.a, p.b { color: red; display:none }</style><p class='c b'>x</p>",
        "<title>x</title><textarea>x</textarea><script>x</script><svg><text>x</text></svg>",
        "<!-- x --><template>x</template>",
        "<img alt='x' src='https://a.example/x.png'>&nbsp;<p>&zwnj;&shy;&#8203;</p>",
        "<table style='display:none'><tr><td>x</table><table><tr style='display:none'><td>x</table>",
        "<ul><li style='display:none'>x</li></ul>",
    ] {
        assert_eq!(page(&format!("{html}<p>Seen</p>")), ["Seen"], "{html}");
    }
    assert_eq!(page("<td style='font-size:0'><span style='font-size:14px'>Seen</span>"), ["Seen"]);
}

#[test]
fn only_harmless_links_can_be_clicked() {
    let html = "<a href='javascript:x()'>a</a> <a href=' HTTPS://A.example/ü '>b</a> \
        <a href='//c.example/x'>c</a> <a href='data:text/html,x'>d</a> <a href='mailto:e@e.example'>e</a> \
        <a href='file:///etc/passwd'>f</a> <a href='#top'>g</a> <a href='https://аpple.example'>h</a>";
    assert_eq!(
        page(html),
        ["a [b](https://a.example/%C3%BC) [c](https://c.example/x) d [e](mailto:e@e.example) f g \
          [h](https://xn--pple-43d.example/)"]
    );
}

#[test]
fn links_in_a_text_are_found() {
    let text = "See https://a.example/x_(y), (www.b.example/q?a=1&b=2) or <http://c.example>. \
        Write to ana.b+c@d.example, or a@b or @ana. HTTP://E.example!";
    let expected = "See [https://a.example/x_(y)](https://a.example/x_(y)), \
        ([www.b.example/q?a=1&b=2](https://www.b.example/q?a=1&b=2)) or \
        <[http://c.example](http://c.example/)>. Write to \
        [ana.b+c@d.example](mailto:ana.b+c@d.example), or a@b or @ana. \
        [HTTP://E.example](http://e.example/)!";
    assert_eq!(outline(&letter("text/plain", text).letter.parts), [expected]);
    assert_eq!(
        page(&format!("<p>{}</p>", text.replace('&', "&amp;").replace('<', "&lt;"))),
        [expected]
    );
}

#[test]
fn a_letter_of_pictures_says_what_they_show() {
    let html = "<a href='https://a.example/1'><img alt='Big sale' src='https://a.example/1.png'></a>\
        <a href='https://a.example/2'><img alt='Shoes' src='x.png'></a><a href='https://a.example/2'>All shoes</a>";
    assert_eq!(page(html), ["[Big sale](https://a.example/1) [All shoes](https://a.example/2)"]);
    assert_eq!(
        page("<img alt='Merry Christmas' src='https://a.example/1.png'>"),
        ["Merry Christmas"]
    );
}

#[test]
fn plain_text_keeps_its_shape() {
    let text = "Dear Ben,\n\nthis is a long line that some program has broken after seventy two letters\nor so, \
        and it goes on.\nShort line.\nAnother one.\n\n- one\n- two\n  goes on\n\n1. first\n2. second\n\n\
        24. December is\na day.\n\n```\na  b\n```\n-- \nAna\n- A.";
    assert_eq!(
        outline(&letter("text/plain", text).letter.parts),
        [
            "Dear Ben,",
            "this is a long line that some program has broken after seventy two letters or so, \
             and it goes on.\nShort line.\nAnother one.",
            "• one",
            "• two goes on",
            "1. first",
            "2. second",
            "24. December is\na day.",
            "`a  b`",
            "---",
            "Ana\n- A.",
        ]
    );
    let flowed = "Content-Type: text/plain; format=flowed; delsp=no\n\nOne long \nline.\n> A long \n> quote.\n";
    assert_eq!(outline(&super::read(flowed).letter.parts), ["One long line.", "> A long quote."]);
}

#[test]
fn an_empty_page_gives_way_to_the_text() {
    let letter = "Content-Type: multipart/alternative; boundary=b\n\n--b\nContent-Type: text/plain\n\nHello\n\
        --b\nContent-Type: text/html\n\n<html><body><p>&nbsp;</p></body></html>\n--b--\n";
    assert_eq!(super::read(letter).text, "Hello");
}
