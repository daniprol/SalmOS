//! Letters drawn by a real Chromium, with a small website on this computer that writes down who asks it.
//! Run it after a change of `original.rs` or of the browser:
//! `cargo test -p os-adapters -- --ignored real`. It needs a Chromium on the `PATH`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use os_core::picture::Picture;

use super::super::original::{OriginalPage, draw, draw_with, original_page};
use super::*;

const RED: u32 = 0xff0000;
const GREEN: u32 = 0x00ff00;

/// Answers everything with a green picture. Returns its address and what it was asked for.
fn website() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let list = asked.clone();
    thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut line = String::new();
            BufReader::new(connection.try_clone().unwrap()).read_line(&mut line).unwrap();
            if line.is_empty() {
                continue;
            }
            list.lock().unwrap().push(line.split(' ').nth(1).unwrap_or_default().into());
            let body = "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'>\
                <rect width='100' height='100' fill='#0f0'/></svg>";
            let _ = write!(
                connection,
                "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (address, asked)
}

fn at(picture: &Picture, x: u32, y: u32) -> u32 {
    picture.pixels[(y * picture.w + x) as usize]
}

fn read_page(html: &str, pictures: bool) -> OriginalPage {
    let raw = format!("Content-Type: text/html; charset=utf-8\n\n{html}");
    original_page(raw.as_bytes(), pictures).unwrap()
}

#[test]
#[ignore = "needs a Chromium"]
fn real_letters_are_drawn_whole() {
    let html = "<style>body, div { margin: 0; padding: 0 } .r { background: #f00; height: 3000px }</style>\
        <div class='r'></div><div style='background:#0f0;height:20px'></div>";
    let picture = draw(None, &read_page(html, false), 500, false).unwrap();
    assert_eq!((picture.w, picture.pixels.len()), (500, (picture.w * picture.h) as usize));
    assert!((3020..3060).contains(&picture.h), "{}", picture.h);
    assert_eq!((at(&picture, 250, 100), at(&picture, 250, 2900)), (RED, RED));
    assert_eq!(at(&picture, 250, 3018), GREEN);

    let endless = read_page(&html.replace("3000px", "90000px"), false);
    assert_eq!(draw(None, &endless, 300, false).unwrap().h, 12_000);
    let small = draw(None, &read_page("<p>Hi</p>", false), 300, false).unwrap();
    assert_eq!(small.h, 100);
    let logo = original_page(&raw(OUTLOOK), false).unwrap();
    assert!(draw(None, &logo, 700, false).unwrap().h > 100);
}

#[test]
#[ignore = "needs a Chromium"]
fn real_letters_tell_nobody_that_they_were_read() {
    let (site, asked) = website();
    let html = format!(
        "<style>body {{ margin: 0 }} div {{ height: 100px; background: url({site}/css) }}</style>\
         <img src='{site}/img' width=100 height=100 style='display:block'><div></div>\
         <img srcset='{site}/set 1x'><table background='{site}/table'><tr><td>x</table>"
    );
    let allow = |_: &str| true;
    draw(None, &read_page(&html, false), 400, false).unwrap();
    // A page that got past the rules for letters, and even asks for the network of this computer.
    let evil = format!(
        "<link rel=stylesheet href='{site}/sheet'>\
         <link rel=preconnect href='{site}'><link rel=prefetch href='{site}/prefetch'>{html}\
         <script>fetch('{site}/script'); document.body.textContent = 'ran'</script>\
         <iframe src='{site}/frame'></iframe><object data='{site}/object'></object>\
         <video src='{site}/video' autoplay></video>"
    );
    let evil = OriginalPage { html: evil, links: Vec::new() };
    draw(None, &evil, 400, false).unwrap();
    // One that wants to go somewhere else may have no picture, but it stays where it is.
    let refresh = format!("<meta http-equiv=refresh content='0;url={site}/refresh'>Hi");
    let _ = draw(None, &OriginalPage { html: refresh, links: Vec::new() }, 400, false);
    // The person allowed pictures, but this one is in their own network.
    let evil = OriginalPage { html: evil.html.replace("rel=prefetch", "rel=x"), ..evil };
    draw(None, &evil, 400, true).unwrap();
    assert_eq!(*asked.lock().unwrap(), Vec::<String>::new());

    let picture = draw_with(None, &read_page(&html, true), 400, Some(&allow)).unwrap();
    assert_eq!((at(&picture, 50, 50), at(&picture, 350, 150)), (GREEN, GREEN));
    let mut paths = std::mem::take(&mut *asked.lock().unwrap());
    paths.sort();
    assert_eq!(paths, ["/css", "/img", "/set", "/table"]);
    draw_with(None, &evil, 400, Some(&allow)).unwrap();
    let paths = asked.lock().unwrap().clone();
    for path in ["/sheet", "/script", "/frame", "/object", "/video"] {
        assert!(!paths.iter().any(|it| it == path), "{path}");
    }
}

#[test]
fn a_browser_that_is_not_there_is_a_clear_problem() {
    let page = read_page("<p>Hi</p>", false);
    let problem = draw(Some(Path::new("/no/such/browser")), &page, 300, false).unwrap_err();
    assert!(problem.to_string().contains("start"), "{problem}");
}
