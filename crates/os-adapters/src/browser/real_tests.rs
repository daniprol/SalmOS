//! The same with a real Chromium and a small website on this computer. Run it after a change of
//! this module: `cargo test -p os-adapters -- --ignored real`. It needs a Chromium on the `PATH`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use os_core::page::{FieldValue, Filled, Page, PageLink, PageOption, Picture, Touch, Words};
use os_core::{Browsed, OsError, PageAction, PagePart};
use serde_json::json;

mod scales;
mod tabs;

const SHOP: &str = r#"<!doctype html><title>Shop</title>
<nav aria-label="Main"><a href="/">Home</a><a href="/thanks">Thanks</a></nav>
<h1>Fish <a href="/thanks" target="_blank">today</a></h1>
<p>Fresh <b>sal</b>mon and <code>code</code>.</p>
<form action="/thanks">
  <label>Name <input name="name"></label>
  <input type="password" aria-label="PIN" value="1234">
  <label><input type="checkbox" name="gift"> Gift</label>
  <select name="size" aria-label="Size"><option>Small</option><option>Large</option></select>
  <button>Send</button>
</form>
<button onclick="this.textContent = confirm('Sure?') ? 'yes' : 'no'">Ask</button>
<a href="/fish.zip">Catalog</a>
<a href="javascript:buy()">Pay</a> <a href='#' onclick="buy()">Order</a>
<a href="/terms" onclick="buy(); return false">Terms</a>
<button onclick="history.pushState({}, '', '/news'); document.body.textContent = 'News'">News</button>
<script>
const buy = () => { document.title = 'Bought' };
document.modelContext?.registerTool({
  name: 'price', description: 'The price of a fish',
  inputSchema: { type: 'object', properties: { fish: { type: 'string' } } },
  execute: async ({ fish }) => ({ content: [{ type: 'text', text: fish + ' costs 9' }] }),
});</script>"#;

/// It writes down what happens to it.
const PLAY: &str = r#"<!doctype html><title>Play</title>
<style>body { margin: 0; height: 3000px } body > * { position: absolute; left: 10px }</style>
<p style="top: 0" id="log">start</p>
<input style="top: 60px" type="password">
<select style="top: 100px"><option>Small</option><option>Large</option></select>
<input style="top: 130px; width: 90px" aria-label="Me">
<div style="top: 160px; width: 90px; height: 20px" contenteditable></div>
<button style="top: 200px" onclick="window.open('/thanks')">New window</button>
<script>
const log = document.querySelector('#log');
const say = () => document.title = [
  document.querySelector('input').value, document.querySelector('select').value, scrollY, innerWidth,
].join(' ');
for (const kind of ['input', 'scroll', 'resize']) addEventListener(kind, say);
</script>"#;

/// It never stops moving.
const VIDEO: &str = r#"<!doctype html><title>Video</title><script>
let color = 0;
const next = () => {
  document.documentElement.style.background = `rgb(${color = (color + 9) % 256}, 0, 0)`;
  requestAnimationFrame(next);
};
next();
</script>"#;

/// Stores a cookie, and has all of them as its title.
const COOKIE: &str = "<!doctype html><title></title><script>
document.cookie = location.search.slice(1);
document.title = document.cookie;
</script>";

/// Starts the website and returns its address.
fn website() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            thread::spawn(move || {
                let mut lines = BufReader::new(connection.try_clone().unwrap()).lines();
                // Chromium also opens connections that it never uses.
                let Some(Ok(request)) = lines.next() else { return };
                lines.take_while(|line| line.as_ref().is_ok_and(|line| !line.is_empty())).count();
                let path = request.split(' ').nth(1).unwrap_or_default();
                let (kind, body) = match path {
                    "/" => ("text/html", SHOP.to_string()),
                    "/play" => ("text/html", PLAY.into()),
                    path if path.starts_with("/cookie") => ("text/html", COOKIE.into()),
                    "/press" => ("text/html", PRESS.into()),
                    "/video" => ("text/html", VIDEO.into()),
                    "/fish.zip" => ("application/zip", "PK".into()),
                    path => ("text/html", format!("<title>Thanks</title><p>{path}</p>")),
                };
                let length = body.len();
                let _ = write!(
                    connection,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n\
                     Connection: close\r\n\r\n{body}"
                );
            });
        }
    });
    address
}

fn page(result: Result<Browsed, OsError>) -> Page {
    match result {
        Ok(Browsed::Page(page)) => page,
        other => panic!("{other:?}"),
    }
}

/// All the text of a page.
fn text(page: &Page) -> String {
    let words = |words: &[Words]| words.iter().map(|it| it.text.as_str()).collect::<String>();
    let part = |part: &PagePart| match part {
        PagePart::Heading { words: it } | PagePart::Paragraph { words: it } => words(it),
        PagePart::Missing { text } => text.clone(),
        other => format!("{other:?}"),
    };
    page.parts.iter().map(part).collect::<Vec<_>>().join("\n")
}

fn button(page: &Page, wanted: &str) -> PageOption {
    let found = page.parts.iter().find_map(|part| match part {
        PagePart::Button { node, label, .. } if label == wanted => Some(*node),
        _ => None,
    });
    page.button(found.unwrap()).unwrap()
}

fn link(page: &Page, wanted: &str) -> PageLink {
    let words = page.parts.iter().flat_map(|part| match part {
        PagePart::Heading { words } | PagePart::Paragraph { words } => &words[..],
        PagePart::Menu { links, .. } => links,
        _ => &[],
    });
    words.clone().find(|it| it.text == wanted).unwrap().link.clone().unwrap()
}

#[test]
#[ignore = "needs a Chromium"]
fn real_pages_can_be_read_and_used() {
    let site = website();
    let browser = super::connect(None);
    let act = |action| browser("window", &action, 100);
    let open = || page(act(PageAction::Open { url: format!("{site}/") }));
    let fill = |page: &Page, fields, button| PageAction::Fill {
        visit: page.visit.clone(),
        site: "here".into(),
        fields,
        button: Some(button),
        enter: None,
    };

    let shop = open();
    assert_eq!((shop.title.as_str(), shop.can_go_back), ("Shop", false));
    let all = text(&shop);
    assert!(all.contains("Fish today") && all.contains("Fresh salmon and code."), "{all}");
    assert!(all.contains("so it has no field for: PIN") && !all.contains("1234"), "{all}");

    // The form, with all kinds of fields.
    let mut fields = Vec::new();
    for part in &shop.parts {
        let (node, value) = match part {
            PagePart::Field { node, .. } => (*node, FieldValue::Text("Bea & co".into())),
            PagePart::Check { node, .. } => (*node, FieldValue::Checked(true)),
            PagePart::Choice { options, .. } => {
                (options[1].node, FieldValue::Chosen("Large".into()))
            }
            _ => continue,
        };
        fields.push(Filled { node, label: String::new(), value });
    }
    let thanks = page(act(fill(&shop, fields, button(&shop, "Send"))));
    assert_eq!(text(&thanks), "/thanks?name=Bea+%26+co&gift=on&size=Large");
    let old_link =
        PageAction::Follow { visit: shop.visit.clone(), link: link(&shop, "Thanks"), click: true };
    assert!(act(old_link).unwrap_err().to_string().contains("has changed"));
    assert_eq!(page(act(PageAction::Back)).title, "Shop");

    // A link for a new window, a question of the page, and a page that only changes its address.
    let shop = open();
    let follow = |page: &Page, name: &str| {
        act(PageAction::Follow { visit: page.visit.clone(), link: link(page, name), click: true })
    };
    assert_eq!(text(&page(follow(&shop, "today"))), "/thanks");
    let shop = open();
    let asked = page(act(fill(&shop, vec![], button(&shop, "Ask"))));
    assert!(text(&asked).starts_with("The page says: Sure?"));
    button(&asked, "no");
    assert!(follow(&asked, "Catalog").unwrap_err().to_string().contains("download"));
    let news = page(act(fill(&asked, vec![], button(&asked, "News"))));
    assert_eq!((text(&news).as_str(), news.url), ("News", format!("{site}/news")));
    assert_ne!(news.visit, asked.visit);

    // Only a new Chromium lets sites have tools.
    let shop = open();
    if let Some(tool) = shop.tools.first() {
        let input = json!({ "fish": "Salmon" });
        let (visit, name) = (shop.visit.clone(), tool.name.clone());
        let after = page(act(PageAction::UseTool { visit, site: "here".into(), name, input }));
        assert!(text(&after).starts_with("The page says: Salmon costs 9"));
    } else {
        eprintln!("this Chromium has no WebMCP");
    }
}

#[test]
#[ignore = "needs a Chromium"]
fn real_pages_can_be_used_by_hand() {
    [100, 125, 200].into_iter().for_each(use_by_hand);
}

/// The hand is on the picture, which has more pixels at a larger scale.
fn use_by_hand(scale: u16) {
    let site = website();
    let pixels = |at: i32| at * i32::from(scale) / 100;
    let browser = super::connect(None);
    let act = |action| browser("window", &action, scale);
    page(act(PageAction::Open { url: format!("{site}/play") }));
    let touch = |touches: Vec<Touch>| match act(PageAction::Touch { touches }) {
        Ok(Browsed::Picture(look)) => look.picture,
        // The next page is on its way.
        Ok(Browsed::Nothing) => Picture::default(),
        other => panic!("{other:?}"),
    };
    let click = |x, y| {
        let (x, y) = (pixels(x), pixels(y));
        touch(vec![Touch::Press { x, y, clicks: 1 }, Touch::Release { x, y }]);
    };
    let title = || page(act(PageAction::Turn { section: 0 })).title;

    let picture = touch(vec![Touch::Size { w: 500, h: 300 }]);
    assert_eq!((picture.w as i32, picture.h as i32), (pixels(500), pixels(300)));
    assert_eq!(picture.pixels.len() as u32, picture.w * picture.h);
    click(20, 70);
    let keys = |keys: &str| Touch::Key(keys.parse().unwrap());
    touch(vec![
        Touch::Text("x".into()),
        keys("ctrl+a"),
        Touch::Text("s".into()),
        Touch::Text("é".into()),
        Touch::Text("cret".into()),
        keys("backspace"),
    ]);
    assert_eq!(title(), "sécre Small 0 500");
    // The list of a `select` is a part of the page, so the picture shows it.
    click(20, 110);
    click(40, 160);
    assert_eq!(title(), "sécre Large 0 500");
    touch(vec![Touch::Wheel { x: pixels(100), y: pixels(100), dy: 120 }]);
    assert_eq!(title(), "sécre Large 120 500");

    // What the person types there is for the page alone.
    let typed = |x, y, words: &str| {
        click(x, y);
        touch(vec![Touch::Text(words.into())]);
    };
    touch(vec![Touch::Wheel { x: pixels(100), y: pixels(100), dy: -120 }]);
    typed(20, 140, "Bea");
    typed(20, 170, "Dear Bea");
    let page_now = page(act(PageAction::Turn { section: 0 }));
    let all = format!("{:?}", page_now.parts);
    assert!(all.contains("Me") && !all.contains("Bea"), "{all}");
    // Out of the field, because its caret blinks.
    click(400, 20);
    touch(vec![Touch::Wheel { x: pixels(100), y: pixels(100), dy: 120 }]);

    // Nothing changes anymore, and nobody waits for ever.
    while act(PageAction::Look { wait: true }).unwrap() != Browsed::Nothing {}
    let (x, y) = (pixels(20), pixels(90));
    let button = vec![Touch::Press { x, y, clicks: 1 }, Touch::Release { x, y }];
    let mut seen = act(PageAction::Touch { touches: button }).unwrap();
    let new = loop {
        match seen {
            Browsed::Page(page) => break page,
            _ => seen = act(PageAction::Look { wait: true }).unwrap(),
        }
    };
    assert_eq!((text(&new).as_str(), new.can_go_back, new.tab), ("/thanks", false, 1));
}

/// Its buttons say in the title how they were pressed.
const PRESS: &str = r#"<!doctype html><title>Press</title><body style="height: 5000px"><script>
const add = (name, press) => {
  const button = document.body.appendChild(document.createElement('button'));
  button.textContent = name;
  button.onclick = event => press(event, button);
  return button;
};
const say = event => { document.title = event.isTrusted ? 'a mouse' : 'a script' };
add('Far', say).style = 'position: absolute; top: 4000px';
add('Under', say).style = 'position: absolute; top: 100px; left: 100px';
add('Over', say).style = 'position: absolute; top: 50px; left: 50px; width: 300px; height: 300px';
const pay = add('Pay 10', say);
add('Raise', () => { pay.textContent = 'Pay 1000' });
</script>"#;

#[test]
#[ignore = "needs a Chromium"]
fn real_buttons_are_pressed_with_the_mouse() {
    let site = website();
    let browser = super::connect(None);
    let shop = page(browser("window", &PageAction::Open { url: format!("{site}/press") }, 100));
    let press = |name| {
        browser(
            "window",
            &PageAction::Fill {
                visit: shop.visit.clone(),
                site: "here".into(),
                fields: Vec::new(),
                button: Some(button(&shop, name)),
                enter: None,
            },
            100,
        )
    };
    assert_eq!(page(press("Far")).title, "a mouse");
    assert_eq!(page(press("Under")).title, "a script", "the other button gets no click");
    assert_eq!(page(press("Pay 10")).title, "a mouse");
    page(press("Raise"));
    assert!(press("Pay 10").unwrap_err().to_string().contains("has changed"));
}

#[test]
#[ignore = "needs a Chromium"]
fn real_pages_move_smoothly() {
    let site = website();
    let browser = super::connect(None);
    let act = |action| browser("window", &action, 100);
    // The second one is another site for Chromium, so it gets another process.
    for site in [site.clone(), site.replace("127.0.0.1", "localhost")] {
        page(act(PageAction::Open { url: format!("{site}/video") }));
        let start = Instant::now();
        for wait in std::iter::once(false).chain([true; 40]) {
            let look = act(PageAction::Look { wait }).unwrap();
            assert!(matches!(look, Browsed::Picture(_)), "{look:?}");
        }
        eprintln!("{:.0} pictures per second", 41.0 / start.elapsed().as_secs_f32());
        assert!(start.elapsed() < Duration::from_secs(5), "one at a time takes twice as long");
    }
}

#[test]
#[ignore = "needs a Chromium"]
fn real_windows_share_a_chromium_but_no_cookies() {
    let site = website();
    let browser = super::connect(None);
    let open = |window, path| {
        page(browser(window, &PageAction::Open { url: format!("{site}{path}") }, 100))
    };
    let close = |window| browser(window, &PageAction::Close, 100).unwrap();
    let title = |window| page(browser(window, &PageAction::Turn { section: 0 }, 100)).title;
    open("first", "/cookie?fish=salmon");
    open("second", "/cookie?");
    assert_eq!(open("first", "/cookie?").title, "fish=salmon");
    assert_eq!(title("second"), "");

    // Both can move at the same time.
    let looks = |window| {
        page(browser(window, &PageAction::Open { url: format!("{site}/video") }, 100));
        let start = Instant::now();
        for wait in std::iter::once(false).chain([true; 20]) {
            let look = browser(window, &PageAction::Look { wait }, 100).unwrap();
            assert!(matches!(look, Browsed::Picture(_)), "{look:?}");
        }
        assert!(start.elapsed() < Duration::from_secs(5));
    };
    thread::scope(|scope| {
        scope.spawn(|| looks("first"));
        looks("second");
    });

    // The end of a window is not the end of the others, and forgets its cookies.
    close("first");
    assert_eq!(title("second"), "Video");
    assert_eq!(open("first", "/cookie?").title, "");
    close("first");
    close("second");
    assert_eq!(open("first", "/cookie?").title, "", "a new Chromium");
}

#[test]
#[ignore = "needs a Chromium"]
fn real_links_run_no_script_for_others() {
    let site = website();
    let browser = super::connect(None);
    let act = |action| browser("window", &action, 100);
    let shop = || page(act(PageAction::Open { url: format!("{site}/") }));
    let follow = |click| {
        let shop = shop();
        let link = link(&shop, "Terms");
        page(act(PageAction::Follow { visit: shop.visit, link, click }))
    };
    assert_eq!(follow(true).title, "Bought", "the person's own click");
    let terms = follow(false);
    assert_eq!((terms.title.as_str(), text(&terms).as_str()), ("Thanks", "/terms"));
    // These lead nowhere, so they are buttons.
    for name in ["Pay", "Order"] {
        let shop = shop();
        let link = link(&shop, name);
        assert_eq!(link.url, "");
        let nowhere = PageAction::Follow { visit: shop.visit.clone(), link, click: false };
        if let Ok(Browsed::Page(page)) = act(nowhere) {
            assert_eq!(page.title, "Shop");
        }
    }
}
