use std::io::Write as _;

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use super::decode::decode;
use super::in_text::shown;

pub(crate) fn encoded(image: impl Into<image::DynamicImage>, format: ImageFormat) -> Vec<u8> {
    let mut file = std::io::Cursor::new(Vec::new());
    image.into().write_to(&mut file, format).unwrap();
    file.into_inner()
}

/// A PDF with a page for each content stream, each 200 by 100 points.
pub(crate) fn pdf(contents: &[&str]) -> Vec<u8> {
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string()];
    let kids: Vec<String> = (0..contents.len()).map(|n| format!("{} 0 R", 3 + n * 2)).collect();
    let count = contents.len();
    objects.push(format!("<< /Type /Pages /Count {count} /Kids [{}] >>", kids.join(" ")));
    for (n, content) in contents.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] \
             /Resources << /Font << /F << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Contents {} 0 R >>",
            4 + n * 2
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut places = Vec::new();
    for (n, object) in objects.iter().enumerate() {
        places.push(file.len());
        write!(file, "{} 0 obj\n{object}\nendobj\n", n + 1).unwrap();
    }
    let table = file.len();
    write!(file, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).unwrap();
    places.iter().for_each(|place| writeln!(file, "{place:010} 00000 n ").unwrap());
    let size = objects.len() + 1;
    write!(file, "trailer << /Size {size} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF").unwrap();
    file
}

#[test]
fn every_kind_of_photo_opens() {
    let photo = RgbImage::from_pixel(30, 20, Rgb([200, 100, 0]));
    let kinds = [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::Gif,
        ImageFormat::Bmp,
        ImageFormat::WebP,
    ];
    for kind in kinds {
        let opened = decode(encoded(photo.clone(), kind), 0).unwrap();
        assert_eq!((opened.width, opened.height, opened.pages), (30, 20, 1), "{kind:?}");
        let [_, red, green, _] = opened.picture.pixels[0].to_be_bytes();
        assert!(red.abs_diff(200) < 9 && green.abs_diff(100) < 9, "{kind:?}: {red} {green}");
    }
}

#[test]
fn a_large_photo_gets_smaller_and_holes_become_white() {
    let photo = RgbaImage::from_pixel(3000, 1000, Rgba([0, 0, 0, 0]));
    let opened = decode(encoded(photo, ImageFormat::Png), 0).unwrap();
    assert_eq!((opened.width, opened.height), (3000, 1000));
    assert_eq!((opened.picture.w, opened.picture.h), (1200, 400));
    assert!(opened.picture.pixels.iter().all(|pixel| *pixel == 0xffffff));
}

#[test]
fn a_page_of_a_pdf_is_drawn_on_white_paper() {
    let file = pdf(&["1 0 0 rg 0 0 100 100 re f", "0 0 1 rg 0 0 200 100 re f"]);
    let first = decode(file.clone(), 0).unwrap();
    assert_eq!((first.pages, first.width, first.height), (2, 200, 100));
    assert_eq!((first.picture.w, first.picture.h), (1200, 600));
    let row = &first.picture.pixels[1200 * 300..1200 * 301];
    assert_eq!((row[100], row[1100]), (0xff0000, 0xffffff));
    let last = decode(file, 99).unwrap();
    assert_eq!((last.page, last.picture.pixels[600]), (1, 0x0000ff), "there are only two");
}

#[test]
fn a_file_that_makes_no_sense_is_explained() {
    let mut cut = encoded(RgbImage::new(64, 64), ImageFormat::Png);
    cut.truncate(60);
    // It claims to have 65535 by 65535 pixels in 26 bytes.
    let bomb = b"GIF89a\xff\xff\xff\xff\x00\x00\x00\x2c\x00\x00\x00\x00\xff\xff\xff\xff\x00\x02";
    for (file, problem) in [
        (Vec::new(), "can't show this kind"),
        (b"just a text".to_vec(), "can't show this kind"),
        (cut, "broken"),
        (bomb.to_vec(), "too large"),
        (b"%PDF-1.4 and nothing else".to_vec(), "PDF"),
    ] {
        let error = decode(file, 0).unwrap_err();
        assert!(error.contains(problem), "{error}");
    }
}

#[cfg(unix)]
mod reader {
    use std::fs;

    use super::super::*;

    /// Opens a file with a shell script in place of the reader.
    fn with_script(script: &str, timeout: Duration) -> Result<OpenedPicture, OsError> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        fs::write(&path, "x").unwrap();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        open(command, &path, timeout)
    }

    #[test]
    fn a_reader_that_crashes_or_talks_nonsense_is_a_broken_file() {
        for script in ["exit 1", "kill -9 $$", "echo '{\"page\"", "/bin/echo hello"] {
            assert!(with_script(script, TIMEOUT).is_err(), "{script}");
        }
        let short = r#"echo '{"picture":{"w":9,"h":9,"pixels":[]},"page":0,"pages":1,"width":9,"height":9}'"#;
        assert!(with_script(short, TIMEOUT).unwrap_err().to_string().contains("broken"));
    }

    #[test]
    fn a_reader_that_never_ends_is_ended() {
        let error = with_script("while :; do :; done", Duration::from_millis(50)).unwrap_err();
        assert!(error.to_string().contains("too long"));
    }

    #[test]
    fn a_reader_that_writes_for_ever_is_ended() {
        assert!(with_script("while :; do echo no; done", TIMEOUT).is_err());
    }

    #[test]
    fn only_files_are_opened() {
        let error = open(Command::new("/bin/sh"), Path::new("/"), TIMEOUT).unwrap_err();
        assert!(error.to_string().contains("not a file"));
    }
}

#[test]
fn a_picture_in_a_text_has_the_pixels_that_it_shows() {
    let mut photo = RgbImage::from_pixel(400, 200, Rgb([200, 100, 0]));
    (0..200).for_each(|y| photo.put_pixel(0, y, Rgb([0, 0, 255])));
    let found = |file: Vec<u8>, cut| os_docx::Found {
        letter: 'a',
        w: 50,
        h: 25,
        is_alone: true,
        cut,
        file,
    };
    let file = encoded(photo.clone(), ImageFormat::Png);
    let it = shown(&found(file.clone(), [0.0; 4]), 2.0).unwrap();
    assert_eq!((it.w, it.h, it.picture.w, it.picture.h), (50, 25, 100, 50));
    assert_eq!((it.is_alone, it.is_photo), (true, false));

    // What the author has cut off is not in it.
    let cut = shown(&found(file.clone(), [0.5, 0.0, 0.25, 0.5]), 100.0).unwrap();
    assert_eq!((cut.picture.w, cut.picture.h), (100, 100));
    assert!(cut.picture.pixels.iter().all(|pixel| *pixel == 0xc86400));
    assert!(shown(&found(file, [0.6, 0.0, 0.6, 0.0]), 2.0).is_none());

    assert!(shown(&found(encoded(photo, ImageFormat::Jpeg), [0.0; 4]), 2.0).unwrap().is_photo);
    assert!(shown(&found(b"a drawing of Windows".to_vec(), [0.0; 4]), 2.0).is_none());
}
