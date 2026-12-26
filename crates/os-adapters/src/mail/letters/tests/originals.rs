//! Letters as their senders designed them, without their tricks.

use os_core::mail::OriginalLink;

use super::super::css;
use super::super::original::{OriginalPage, original_page};
use super::*;

fn page(html: &str, pictures: bool) -> String {
    let raw = format!("Content-Type: text/html; charset=utf-8\n\n{html}");
    let page = original_page(raw.as_bytes(), pictures).unwrap().html;
    page.split_once("<body>").unwrap().1.strip_suffix("</body></html>").unwrap().into()
}

#[test]
fn nothing_that_runs_or_loads_survives() {
    let OriginalPage { html, links } = original_page(&raw(PHISHING), false).unwrap();
    let small = html.to_lowercase();
    for word in [
        "evil",
        "script:",
        "<script",
        "onload",
        "onclick",
        "onerror",
        "onmouseover",
        "<form",
        "<input",
        "<iframe",
        "<object",
        "<svg",
        "<base",
        "refresh",
        "@import",
        "expression",
        "<link",
        "srcset",
        "http:",
        "https:",
    ] {
        assert!(!small.contains(word), "{word}: {html}");
    }
    assert!(small.contains("content-security-policy") && small.contains("default-src 'none'"));
    assert!(small.contains("img-src data:\">"), "{html}");
    assert!(html.contains("color: red") && html.contains("Entre aquí"), "{html}");
    let url = "https://evil.example/login".to_string();
    assert_eq!(links, [OriginalLink { text: "www.banco.example".into(), url }]);

    let html = original_page(&raw(PHISHING), true).unwrap().html;
    for address in ["bg.png", "p.png", "1.png 1x", "2.png 2x", "css.png"] {
        assert!(html.contains(&format!("https://evil.example/{address}")), "{address}: {html}");
    }
    for address in ["a.css", "frame", "evil.example/o\"", "login", "post", "onerror"] {
        assert!(!html.contains(address), "{address}: {html}");
    }
    assert_eq!(read(PHISHING).letter.outside_pictures, 5);
}

#[test]
fn pictures_of_the_letter_are_in_the_page() {
    let page = original_page(&raw(OUTLOOK), false).unwrap().html;
    assert!(page.contains("src=\"data:image/png;base64,iVBORw0KGgo"), "{page}");
    assert!(page.contains("border-top:solid #E1E1E1 1") && page.contains("Viele Grüße"), "{page}");
    assert!(!page.contains("behavior:url(#") && !page.contains("@font-face"), "{page}");
}

#[test]
fn a_page_keeps_its_look() {
    assert_eq!(
        page("<table width=600 bgcolor='#fff'><tr><td style='color:red' onclick=x>A &amp; B<br></table>", false),
        "<table width=\"600\" bgcolor=\"#fff\"><tbody><tr><td style=\"color:red\">A &amp; B<br></td></tr>\
         </tbody></table>"
            .replace("<table", "<div><table")
            + "</div>"
    );
    assert_eq!(page("<o:p>x</o:p><custom-tag>y</custom-tag>", false), "<div>xy</div>");
    // What a tag hides in a text for another browser stays a text.
    let trick = "<noscript><p title='</noscript><img src=x onerror=y>'></noscript>";
    assert!(!page(trick, true).contains("<img src=x"));
    assert!(!page("<p title='\"><script>x</script>'>", true).contains("<script"));
}

#[test]
fn styles_load_nothing() {
    let without = |style: &str| css::clean(style, &mut |_| None);
    let with = |style: &str| css::clean(style, &mut |it| Some(format!("new:{it}")));
    assert_eq!(without("color: red; width: 50.5%"), "color: red; width: 50.5%");
    for style in [
        "background: url(https://a.example/x) red",
        "background: URL( 'https://a.example/x' ) red",
        "background: u\\72 l(https://a.example/x) red",
        "background: \\75\\72\\6c(\"https://a.example/x\") red",
        "background: image-set('https://a.example/x' 1x, url(https://a.example/x) 2x) red",
        "background: u/**/rl(https://a.example/x) red",
        "background: src('https://a.example/x') red",
        "@import 'https://a.example/x'; a { color: red }",
        "@import url(https://a.example/x) screen; a { color: red }",
        "@\\69mport 'https://a.example/x'; a { color: red }",
        "@font-face { src: url(https://a.example/x) } a { color: red }",
    ] {
        let cleaned = without(style);
        let is_split = style.contains("/**/");
        assert!(is_split || !cleaned.contains("a.example"), "{style}: {cleaned}");
        assert!(cleaned.contains("red") && !cleaned.contains("url("), "{style}: {cleaned}");
    }
    assert_eq!(with("a{background:url(x)}").replace(' ', ""), "a{background:url(new:x)}");
    assert_eq!(
        with("@media (min-width:600px){a>b{margin:0 -1px}}"),
        "@media (min-width:600px){a>b{margin:0 -1px}}"
    );
    assert!(!without("a{content:'</style><script>'}").contains("</style"));
}

#[test]
fn a_letter_in_plain_text_has_no_original() {
    assert_eq!(original_page(b"Subject: x\r\n\r\nHello", false), None);
    assert!(!letter("text/plain", "Hello").letter.has_original);
}
