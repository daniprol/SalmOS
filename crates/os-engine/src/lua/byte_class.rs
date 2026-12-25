//! Which bytes belong to the classes and sets of Lua patterns, such as `%d` and `[a-z_]`.

/// `%a` and the others. A capital letter means the opposite.
pub fn in_class(found: u8, class: u8) -> bool {
    let inside = match class.to_ascii_lowercase() {
        b'a' => found.is_ascii_alphabetic(),
        b'c' => found.is_ascii_control(),
        b'd' => found.is_ascii_digit(),
        b'g' => found.is_ascii_graphic(),
        b'l' => found.is_ascii_lowercase(),
        b'p' => found.is_ascii_punctuation(),
        b's' => matches!(found, b' ' | b'\t'..=b'\r'),
        b'u' => found.is_ascii_uppercase(),
        b'w' => found.is_ascii_alphanumeric(),
        b'x' => found.is_ascii_hexdigit(),
        b'z' => found == 0,
        _ => return class == found,
    };
    inside != class.is_ascii_uppercase()
}

/// `set` still has its brackets, as in `[^%w_a-f]`.
pub fn in_set(found: u8, set: &[u8]) -> bool {
    let inner = &set[1..set.len() - 1];
    let (mut members, wanted) = match inner.strip_prefix(b"^") {
        Some(excluded) => (excluded, false),
        None => (inner, true),
    };
    loop {
        let (matches, rest) = match members {
            [] => return !wanted,
            [b'%', class, rest @ ..] => (in_class(found, *class), rest),
            [first, b'-', last, rest @ ..] => ((*first..=*last).contains(&found), rest),
            [literal, rest @ ..] => (*literal == found, rest),
        };
        if matches {
            return wanted;
        }
        members = rest;
    }
}
