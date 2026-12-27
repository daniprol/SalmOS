//! The files of the website on an ordinary computer. Cloudflare gives out the folder `site` itself.

use axum::extract::Path;
use axum::http::header;
use axum::response::{IntoResponse, Response};

type File = (&'static str, &'static [u8]);

const FILES: &[File] = &[
    ("change.webp", include_bytes!("../../site/static/change.webp")),
    ("film-square.mp4", include_bytes!("../../site/static/film-square.mp4")),
    ("film-square.webp", include_bytes!("../../site/static/film-square.webp")),
    ("film.mp4", include_bytes!("../../site/static/film.mp4")),
    ("film.webp", include_bytes!("../../site/static/film.webp")),
    ("history.webp", include_bytes!("../../site/static/history.webp")),
    ("icons.svg", include_bytes!("../../site/static/icons.svg")),
    ("instrument-medium.woff2", include_bytes!("../../site/static/instrument-medium.woff2")),
    ("instrument-regular.woff2", include_bytes!("../../site/static/instrument-regular.woff2")),
    ("instrument-semibold.woff2", include_bytes!("../../site/static/instrument-semibold.woff2")),
    ("logo.svg", include_bytes!("../../site/static/logo.svg")),
    ("question.webp", include_bytes!("../../site/static/question.webp")),
    ("site.css", include_bytes!("../../site/static/site.css")),
    ("site.js", include_bytes!("../../site/static/site.js")),
    ("social.png", include_bytes!("../../site/static/social.png")),
    ("theme-kde.webp", include_bytes!("../../site/static/theme-kde.webp")),
    ("theme-macos.webp", include_bytes!("../../site/static/theme-macos.webp")),
    ("theme-manga.webp", include_bytes!("../../site/static/theme-manga.webp")),
    ("theme-pop.webp", include_bytes!("../../site/static/theme-pop.webp")),
    ("theme-win95.webp", include_bytes!("../../site/static/theme-win95.webp")),
    ("theme-winxp.webp", include_bytes!("../../site/static/theme-winxp.webp")),
];

pub async fn file(Path(name): Path<String>) -> Response {
    let Some((_, bytes)) = FILES.iter().find(|(known, _)| *known == name) else {
        return super::missing("There is no such file.");
    };
    let kind = match name.rsplit('.').next().unwrap_or_default() {
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "png" => "image/png",
        "woff2" => "font/woff2",
        _ => "video/mp4",
    };
    ([(header::CONTENT_TYPE, kind)], *bytes).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_files_are_here_and_on_cloudflare() {
        let folder =
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/site/static")).unwrap();
        let mut there: Vec<String> =
            folder.map(|it| it.unwrap().file_name().into_string().unwrap()).collect();
        there.sort();
        let known: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
        assert_eq!(known, there);
    }
}
