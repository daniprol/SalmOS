//! The words of a line as they are shown: without the control letters for colors, and with its
//! addresses and the words that somebody made strong.

use os_core::ui::{ChatMark, MarkLook};

/// Reads the text of a line. Colors are left out: they were chosen for another background.
pub fn read(raw: &str) -> (String, Vec<ChatMark>) {
    let mut text = String::new();
    let mut looks = Vec::new();
    let mut is_strong = false;
    let mut letters = raw.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\u{2}' => is_strong = !is_strong,
            '\u{f}' => is_strong = false,
            '\u{3}' => skip_color(&mut letters, 2, |it| it.is_ascii_digit()),
            '\u{4}' => skip_color(&mut letters, 6, |it| it.is_ascii_hexdigit()),
            '\t' => {
                text.push(' ');
                looks.push(None);
            }
            // Letters that turn the direction of the text could make a line look like another one.
            it if it.is_control()
                || matches!(it, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') => {}
            it => {
                text.push(it);
                looks.push(is_strong.then_some(MarkLook::Strong));
            }
        }
    }
    for (from, to) in addresses(&text) {
        looks[from..to].fill(Some(MarkLook::Link));
    }
    let marks = marks(&looks);
    (text, marks)
}

/// The number after a color, and the one for the background after a comma.
fn skip_color(
    letters: &mut std::iter::Peekable<std::str::Chars>,
    digits: usize,
    is_digit: fn(&char) -> bool,
) {
    let skip = |letters: &mut std::iter::Peekable<std::str::Chars>| {
        (0..digits).take_while(|_| letters.next_if(is_digit).is_some()).count()
    };
    if skip(letters) == 0 || letters.peek() != Some(&',') {
        return;
    }
    let mut after = letters.clone();
    after.next();
    if after.peek().is_some_and(is_digit) {
        letters.next();
        skip(letters);
    }
}

fn marks(looks: &[Option<MarkLook>]) -> Vec<ChatMark> {
    let mut marks: Vec<ChatMark> = Vec::new();
    for (at, look) in looks.iter().enumerate() {
        let Some(look) = *look else { continue };
        match marks.last_mut() {
            Some(last) if last.to == at && last.look == look => last.to = at + 1,
            _ => marks.push(ChatMark { from: at, to: at + 1, look }),
        }
    }
    marks
}

/// Where the web addresses are, counted in letters.
fn addresses(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    for word in text.split(' ') {
        let count = word.chars().count();
        let begin = ["https://", "http://", "www."].iter().filter_map(|it| word.find(it)).min();
        if let Some(begin) = begin {
            let address = without_end(&word[begin..]);
            let from = at + word[..begin].chars().count();
            // More than `https://`.
            if address.len() > 9 {
                found.push((from, from + address.chars().count()));
            }
        }
        at += count + 1;
    }
    found
}

/// Without the end of the sentence that the address is in.
fn without_end(mut address: &str) -> &str {
    loop {
        let is_open = address.matches('(').count() < address.matches(')').count();
        let cut = address.strip_suffix(['.', ',', ';', ':', '!', '?', '"', '\'', '>', ']', '»']);
        let cut = cut.or_else(|| address.strip_suffix(')').filter(|_| is_open));
        match cut {
            Some(shorter) => address = shorter,
            None => return address,
        }
    }
}

/// Whether a text has this name in it as a word of its own.
pub fn mentions(text: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let (text, name) = (text.to_lowercase(), name.to_lowercase());
    let is_part = |it: char| it.is_alphanumeric() || it == '_' || it == '-';
    text.match_indices(&name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(is_part) && !after.is_some_and(is_part)
    })
}

/// The time of a line in milliseconds since 1970, from `2026-12-26T13:28:00.123Z`.
pub fn moment(text: &str) -> Option<u64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let numbers = |text: &str, sign| -> Option<Vec<i64>> {
        text.split(sign).map(|part| part.parse().ok()).collect()
    };
    let [year, month, day] = numbers(date, '-')?.try_into().ok()?;
    let (time, part) = time.split_once('.').unwrap_or((time, "0"));
    let [hour, minute, second] = numbers(time, ':')?.try_into().ok()?;
    if !(1970..3000).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    // The years begin in March, so that the day that some have more is their last one.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days =
        year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 719_469;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    let part: u64 = format!("{part:0<3}").get(..3)?.parse().ok()?;
    Some(u64::try_from(seconds).ok()? * 1000 + part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_letters_are_not_shown() {
        let (text, marks) =
            read("\u{3}04,12red\u{3} \u{2}strong\u{2} \u{1f}line\u{f} 3\u{3}5,x\u{202e}");
        assert_eq!(text, "red strong line 3,x");
        assert_eq!(marks, [ChatMark { from: 4, to: 10, look: MarkLook::Strong }]);
    }

    #[test]
    fn addresses_are_found_without_the_sentence_around_them() {
        for (text, address) in [
            ("ñ (see https://a.example/b_(c)).", Some("https://a.example/b_(c)")),
            ("www.a.example, and more", Some("www.a.example")),
            ("<http://a.example/?q=1>", Some("http://a.example/?q=1")),
            ("https:// is nothing", None),
        ] {
            let (_, marks) = read(text);
            let found = marks.first().map(|mark| {
                text.chars().skip(mark.from).take(mark.to - mark.from).collect::<String>()
            });
            assert_eq!(found.as_deref(), address, "{text}");
        }
    }

    #[test]
    fn a_name_counts_only_as_a_whole_word() {
        assert!(mentions("Hola Dani, ¿qué tal?", "dani"));
        assert!(mentions("dani_: or dani", "dani"));
        assert!(!mentions("danielle", "dani"));
        assert!(!mentions("anything", ""));
    }

    #[test]
    fn times_of_the_server_are_read() {
        assert_eq!(moment("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(moment("2026-12-26T13:28:00.5Z"), Some(1_798_291_680_500));
        assert_eq!(moment("2024-02-29T00:00:00Z"), Some(1_709_164_800_000));
        assert_eq!(moment("tomorrow"), None);
    }
}
