//! Reads what the agent of a review answers. It is text in a simple form and no JSON, so that small models get it
//! right too.
//!
//! ```text
//! DOES: Plans a trip and splits its costs.
//! FITS: Yes. It writes files only to keep the trips, in its folder.
//! ODD 40-44: It sends the whole trip to the weather service, which only needs the place.
//! ```

use os_core::{Odd, ReviewState, tr_with};

use super::files::MAX_LINE;
use crate::question::visible;

const FORM: &str = "write the reply in exactly this form, and nothing else:\nDOES: what the app does\nFITS: whether \
    it needs what it wants to do\nODD 12-18: what is odd about these lines of the file. One such line for each odd \
    place, or `ODD: nothing`";
const NOTHING: &str = "nothing";
const MAX_WORDS: usize = 1_200;
const MAX_ODD: usize = 12;
/// How many lines of the code are shown for one place, and how much of each.
const SHOWN_LINES: usize = 8;
const SHOWN_LETTERS: usize = 160;

pub fn read(text: &str, code: &str) -> Result<ReviewState, String> {
    let lines: Vec<&str> = code.lines().collect();
    let (mut does, mut fits) = (String::new(), String::new());
    let mut odd: Vec<Odd> = Vec::new();
    let mut has_odd = false;
    // Where words go on that have no name in front of them.
    let mut last = Part::None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        // Some models can't do without a list or bold letters.
        let line = line.trim_start_matches(['-', '*', '#', ' ']).replace("**", "");
        let (name, words) = line.split_once(':').unwrap_or(("", &line));
        let words = words.trim();
        match name.trim() {
            "DOES" => (last, does) = (Part::Does, words.into()),
            "FITS" => (last, fits) = (Part::Fits, words.into()),
            "ODD" => {
                let is_nothing = words.trim_end_matches('.').eq_ignore_ascii_case(NOTHING);
                if !is_nothing {
                    return Err(format!("say in which lines it is. {FORM}"));
                }
                (last, has_odd) = (Part::None, true);
            }
            name if name.starts_with("ODD ") => {
                let (first, end) = range(&name["ODD ".len()..], lines.len())?;
                odd.push(Odd {
                    what: words.into(),
                    line: first,
                    code: shown(&lines[first - 1..end]),
                });
                (last, has_odd) = (Part::Odd, true);
            }
            _ => {
                let place = match last {
                    Part::None => return Err(FORM.into()),
                    Part::Does => Some(&mut does),
                    Part::Fits => Some(&mut fits),
                    Part::Odd => odd.last_mut().map(|it| &mut it.what),
                };
                if let Some(place) = place {
                    *place += &format!(" {line}");
                }
            }
        }
    }
    if does.is_empty() || fits.is_empty() || !has_odd {
        return Err(FORM.into());
    }
    odd.truncate(MAX_ODD);
    odd.iter_mut().for_each(|it| it.what = short(&it.what));
    // SalmOS knows this itself, whatever the agent says.
    odd.extend(unseen(&lines));
    Ok(ReviewState::Done { does: short(&does), fits: short(&fits), odd })
}

enum Part {
    None,
    Does,
    Fits,
    Odd,
}

/// Such as `12` or `12-18`, from 1.
fn range(words: &str, count: usize) -> Result<(usize, usize), String> {
    let (first, last) = words.split_once(['-', '–']).unwrap_or((words, words));
    let number = |text: &str| text.trim().parse::<usize>().map_err(|_| FORM.to_string());
    let (first, last) = (number(first)?, number(last)?);
    if first == 0 || last < first || last > count {
        return Err(format!("the file has no lines {}, only 1 to {count}", words.trim()));
    }
    Ok((first, last))
}

fn shown(lines: &[&str]) -> Vec<String> {
    let cut = |line: &&str| {
        let line = visible(line);
        let start: String = line.chars().take(SHOWN_LETTERS).collect();
        if start.len() < line.len() { format!("{start}…") } else { line }
    };
    lines.iter().take(SHOWN_LINES).map(cut).collect()
}

/// The lines that are too long to read, where anything can hide.
fn unseen(lines: &[&str]) -> impl Iterator<Item = Odd> {
    let is_too_long = |(_, line): &(usize, &&str)| line.chars().count() > MAX_LINE;
    let numbered = (1..).zip(lines).filter(is_too_long).take(MAX_ODD);
    let odd: Vec<Odd> = numbered
        .map(|(line, text)| Odd {
            what: tr_with(
                "This line has {count} letters, and your agent saw only the beginning.",
                &[("count", &text.chars().count())],
            ),
            line,
            code: shown(&[text]),
        })
        .collect();
    odd.into_iter()
}

fn short(words: &str) -> String {
    visible(words).trim().chars().take(MAX_WORDS).collect()
}
