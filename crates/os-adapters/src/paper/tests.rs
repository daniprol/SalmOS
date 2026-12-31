use image::{GenericImageView, ImageFormat, Rgb, RgbImage};
use os_core::Want;

use super::reading::read;
use crate::picture::tests::{encoded, pdf};

const TABLE: &str = "BT /F 10 Tf 10 80 Td (Invoice 7) Tj ET \
                     BT /F 10 Tf 10 50 Td (Oak shelf) Tj ET BT /F 10 Tf 150 50 Td (120.50) Tj ET";
const SCAN: &str = "0 0 1 rg 0 0 200 100 re f";

#[test]
fn a_page_has_words_or_else_a_picture() {
    let file = pdf(&[TABLE, SCAN]);
    let paper = read(file.clone(), Want::WordsOrPictures).unwrap();
    assert_eq!((paper.pages, paper.words.len()), (2, 2));
    let lines: Vec<&str> = paper.words[0].lines().collect();
    assert_eq!((lines[0], lines[1]), ("Invoice 7", ""));
    let cells: Vec<&str> = lines[2].split("  ").filter(|it| !it.is_empty()).collect();
    assert_eq!(cells.iter().map(|it| it.trim()).collect::<Vec<_>>(), ["Oak shelf", "120.50"]);
    assert_eq!(paper.words[1], "");
    let shown: Vec<_> = paper.pictures.iter().map(|(page, it)| (*page, it.w, it.h)).collect();
    assert_eq!(shown, [(1, 1600, 800)], "only the page without words");
    assert_eq!(read(file, Want::Words).unwrap().pictures, []);
}

#[test]
fn a_page_with_words_can_be_seen_too() {
    let paper = read(pdf(&[TABLE, SCAN]), Want::Page(0)).unwrap();
    assert_eq!((paper.pages, paper.pictures[0].0, paper.words.len()), (2, 0, 0));
    assert!(read(pdf(&[TABLE]), Want::Page(1)).unwrap_err().contains("no such page"));
}

#[test]
fn only_a_few_pages_of_a_long_scan_come_at_once() {
    let paper = read(pdf(&[SCAN; 20]), Want::WordsOrPictures).unwrap();
    assert_eq!((paper.pages, paper.words.len(), paper.pictures.len()), (20, 20, 8));
}

#[test]
fn a_photo_is_a_small_jpeg_without_words() {
    let photo = RgbImage::from_pixel(4000, 2000, Rgb([200, 100, 0]));
    let file = encoded(photo, ImageFormat::Png);
    let paper = read(file.clone(), Want::WordsOrPictures).unwrap();
    let (_, picture) = &paper.pictures[0];
    assert_eq!((paper.pages, picture.w, picture.h), (1, 1600, 800));
    assert_eq!(picture.kind, "image/jpeg");
    use base64::Engine;
    let jpeg = base64::prelude::BASE64_STANDARD.decode(&picture.data).unwrap();
    let again = image::load_from_memory_with_format(&jpeg, ImageFormat::Jpeg).unwrap();
    assert_eq!(again.dimensions(), (1600, 800));
    assert!(read(file, Want::Words).unwrap_err().contains("no text"));
    assert!(read(b"%PDF-1.4 and nothing else".to_vec(), Want::Words).is_err());
}
