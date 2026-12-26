//! Letters drawn by a real Chromium, with a small website on this computer that writes down who asks it.
//! Run it after a change of `original.rs` or of the browser:
//! `cargo test -p os-adapters -- --ignored real`. It needs a Chromium on the `PATH`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use os_core::picture::Picture;

use super::super::original::{OriginalPage, draw, original_page, outside_pictures};
use super::*;
use crate::mail::pictures::{load, load_with, tests::any_address};

const RED: u32 = 0xff0000;
const GREEN: u32 = 0x00ff00;
/// One green pixel.
const DOT: &[u8] =
    b"GIF89a\x01\0\x01\0\x80\0\0\0\xff\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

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
            let head = "HTTP/1.1 200 OK\r\nContent-Type: image/gif\r\nConnection: close";
            let _ = write!(connection, "{head}\r\nContent-Length: {}\r\n\r\n", DOT.len());
            let _ = connection.write_all(DOT);
        }
    });
    (address, asked)
}

fn at(picture: &Picture, x: u32, y: u32) -> u32 {
    picture.pixels[(y * picture.w + x) as usize]
}

fn read_page(html: &str) -> OriginalPage {
    original_page(&whole(html), HashMap::new()).unwrap()
}

fn whole(html: &str) -> Vec<u8> {
    format!("Content-Type: text/html; charset=utf-8\n\n{html}").into_bytes()
}

#[test]
#[ignore = "needs a Chromium"]
fn real_letters_are_drawn_whole() {
    let html = "<style>body, div { margin: 0; padding: 0 } .r { background: #f00; height: 3000px }</style>\
        <div class='r'></div><div style='background:#0f0;height:20px'></div>";
    let picture = draw(None, &read_page(html), 500).unwrap();
    assert_eq!((picture.w, picture.pixels.len()), (500, (picture.w * picture.h) as usize));
    assert!((3020..3060).contains(&picture.h), "{}", picture.h);
    assert_eq!((at(&picture, 250, 100), at(&picture, 250, 2900)), (RED, RED));
    assert_eq!(at(&picture, 250, 3018), GREEN);

    let endless = read_page(&html.replace("3000px", "90000px"));
    assert_eq!(draw(None, &endless, 300).unwrap().h, 12_000);
    let small = draw(None, &read_page("<p>Hi</p>"), 300).unwrap();
    assert_eq!(small.h, 100);
    let logo = original(&raw(OUTLOOK), false).unwrap();
    assert!(draw(None, &logo, 700).unwrap().h > 100);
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
    draw(None, &read_page(&html), 400).unwrap();
    // A page that got past the rules for letters, and even asks for the network of this computer.
    let evil = format!(
        "<link rel=stylesheet href='{site}/sheet'>\
         <link rel=preconnect href='{site}'><link rel=prefetch href='{site}/prefetch'>{html}\
         <script>fetch('{site}/script'); document.body.textContent = 'ran'</script>\
         <iframe src='{site}/frame'></iframe><object data='{site}/object'></object>\
         <video src='{site}/video' autoplay></video>"
    );
    let evil = OriginalPage { html: evil, links: Vec::new() };
    draw(None, &evil, 400).unwrap();
    // One that wants to go somewhere else may have no picture, but it stays where it is.
    let refresh = format!("<meta http-equiv=refresh content='0;url={site}/refresh'>Hi");
    let _ = draw(None, &OriginalPage { html: refresh, links: Vec::new() }, 400);
    // The person allowed pictures, but these are in their own network.
    let wanted = outside_pictures(&whole(&html));
    assert_eq!((wanted.len(), load(wanted.clone()).len()), (4, 0));
    assert_eq!(*asked.lock().unwrap(), Vec::<String>::new());

    let known = load_with(&any_address(), wanted, &|_| true);
    let picture = draw(None, &original_page(&whole(&html), known).unwrap(), 400).unwrap();
    assert_eq!((at(&picture, 50, 50), at(&picture, 350, 150)), (GREEN, GREEN));
    let mut paths = std::mem::take(&mut *asked.lock().unwrap());
    paths.sort();
    assert_eq!(paths, ["/css", "/img", "/set", "/table"]);
}

#[test]
fn a_browser_that_is_not_there_is_a_clear_problem() {
    let page = read_page("<p>Hi</p>");
    let problem = draw(Some(Path::new("/no/such/browser")), &page, 300).unwrap_err();
    assert!(problem.to_string().contains("start"), "{problem}");
}
