//! Reads what an IMAP server says (RFC 9051). It is tolerant, because servers are not always exact, and it
//! never panics, because a server can be broken or bad.

/// Lists in lists deeper than this are no answer to anything that we ask.
const MOST_DEPTH: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    /// Also numbers, flags, and names such as `BODY[HEADER]`.
    Word(String),
    Bytes(Vec<u8>),
    List(Vec<Value>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ok,
    No,
    Bad,
    Bye,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    /// `tag` is `*` when it is not the end of a command. `code` is what was in `[ ]`.
    Status {
        tag: String,
        kind: Kind,
        code: Vec<Value>,
        text: String,
    },
    Data(Vec<Value>),
    /// The server waits for more.
    More(String),
}

impl Value {
    pub fn text(&self) -> String {
        match self {
            Value::Word(word) => word.clone(),
            Value::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
            Value::Nil | Value::List(_) => String::new(),
        }
    }

    pub fn number(&self) -> Option<u64> {
        self.text().parse().ok()
    }

    pub fn list(&self) -> &[Value] {
        if let Value::List(values) = self { values } else { &[] }
    }

    pub fn is(&self, word: &str) -> bool {
        matches!(self, Value::Word(known) if known.eq_ignore_ascii_case(word))
    }
}

/// The value after a name, such as `UIDNEXT 5`.
pub fn after<'a>(values: &'a [Value], name: &str) -> Option<&'a Value> {
    let place = values.iter().position(|value| value.is(name))?;
    values.get(place + 1)
}

/// The number of bytes that follow a line, when it ends with `{5}`.
pub fn literal_after(line: &[u8]) -> Option<usize> {
    let line = line.strip_suffix(b"}")?;
    let start = line.iter().rposition(|byte| *byte == b'{')?;
    let digits = std::str::from_utf8(&line[start + 1..]).ok()?;
    digits.trim_end_matches('+').parse().ok()
}

/// Reads one answer. The bytes of its literals are in it, right after the `{5}\r\n` that announces them.
pub fn read_response(bytes: &[u8]) -> Response {
    let (tag, rest) = split_word(bytes);
    if tag == "+" {
        return Response::More(String::from_utf8_lossy(rest).into_owned());
    }
    let (word, text) = split_word(rest);
    let kind = match word.to_ascii_uppercase().as_str() {
        "OK" | "PREAUTH" => Kind::Ok,
        "NO" => Kind::No,
        "BAD" => Kind::Bad,
        "BYE" => Kind::Bye,
        _ => {
            let mut reader = Reader { bytes: rest, at: 0 };
            return Response::Data(reader.values(None, 0));
        }
    };
    let mut code = Vec::new();
    let mut text = text;
    if let Some(inside) = text.strip_prefix(b"[") {
        let mut reader = Reader { bytes: inside, at: 0 };
        code = reader.values(Some(b']'), 0);
        text = inside.get(reader.at..).unwrap_or_default();
    }
    Response::Status { tag, kind, code, text: String::from_utf8_lossy(text).trim().to_string() }
}

fn split_word(bytes: &[u8]) -> (String, &[u8]) {
    let end = bytes.iter().position(|byte| *byte == b' ').unwrap_or(bytes.len());
    let rest = bytes.get(end + 1..).unwrap_or_default();
    (String::from_utf8_lossy(&bytes[..end]).into_owned(), rest)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<u8> {
        let byte = self.bytes.get(self.at).copied();
        self.at += 1;
        byte
    }

    /// Everything up to the byte that ends the list, which is read too.
    fn values(&mut self, end: Option<u8>, depth: usize) -> Vec<Value> {
        let mut values = Vec::new();
        while let Some(byte) = self.next() {
            match byte {
                _ if Some(byte) == end => break,
                b' ' | b'\r' | b'\n' | b')' => {}
                b'(' if depth < MOST_DEPTH => {
                    values.push(Value::List(self.values(Some(b')'), depth + 1)));
                }
                b'"' => values.push(Value::Bytes(self.quoted())),
                b'{' => values.push(self.literal()),
                _ => {
                    self.at -= 1;
                    values.push(self.word(end));
                }
            }
        }
        values
    }

    fn quoted(&mut self) -> Vec<u8> {
        let mut text = Vec::new();
        while let Some(byte) = self.next() {
            match byte {
                b'"' => break,
                b'\\' => text.extend(self.next()),
                _ => text.push(byte),
            }
        }
        text
    }

    fn literal(&mut self) -> Value {
        let rest = &self.bytes[self.at..];
        let line = rest.iter().position(|byte| *byte == b'\n').unwrap_or(rest.len());
        let digits = rest[..line].iter().take_while(|byte| byte.is_ascii_digit());
        let count = digits.fold(0_usize, |sum, digit| {
            sum.saturating_mul(10).saturating_add(usize::from(digit - b'0'))
        });
        let start = (line + 1).min(rest.len());
        let end = start.saturating_add(count).min(rest.len());
        self.at += end;
        Value::Bytes(rest[start..end].to_vec())
    }

    /// A word can have brackets with spaces in it: `BODY[HEADER.FIELDS (SUBJECT)]`.
    fn word(&mut self, end: Option<u8>) -> Value {
        let start = self.at;
        let mut open = 0;
        while let Some(byte) = self.bytes.get(self.at) {
            match byte {
                b'[' => open += 1,
                b']' if open > 0 => open -= 1,
                b' ' | b'(' | b')' | b'"' | b'\r' | b'\n' if open == 0 => break,
                _ if Some(*byte) == end && open == 0 => break,
                _ => {}
            }
            self.at += 1;
        }
        // A `(` where no list can be, or anything else that begins nothing.
        if self.at == start {
            self.at += 1;
        }
        let word = String::from_utf8_lossy(&self.bytes[start..self.at.min(self.bytes.len())]);
        if word.eq_ignore_ascii_case("NIL") { Value::Nil } else { Value::Word(word.into_owned()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(text: &str) -> Vec<Value> {
        match read_response(text.as_bytes()) {
            Response::Data(values) => values,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_letter_comes_with_its_bytes_as_they_are() {
        let text = "* 12 FETCH (UID 7 FLAGS (\\Seen $Junk) BODY[HEADER.FIELDS (SUBJECT)] {9}\r\na (b\" c\r\n X \"q\\\"\")";
        let values = data(text);
        assert_eq!((values[0].number(), values[1].is("fetch")), (Some(12), true));
        let parts = values[2].list();
        assert_eq!(after(parts, "UID").and_then(Value::number), Some(7));
        assert_eq!(after(parts, "FLAGS").unwrap().list().len(), 2);
        let letter = after(parts, "BODY[HEADER.FIELDS (SUBJECT)]").unwrap();
        assert_eq!(letter, &Value::Bytes(b"a (b\" c\r\n".to_vec()));
        assert_eq!(after(parts, "X").unwrap().text(), "q\"");
        assert_eq!(
            (literal_after(b"x {9}"), literal_after(b"x {9+}"), literal_after(b"x}")),
            (Some(9), Some(9), None)
        );
    }

    #[test]
    fn a_status_has_a_code_and_free_words() {
        let Response::Status { tag, kind, code, text } =
            read_response(b"a1 OK [COPYUID 38505 304,319:320 3956:3958] it's (done")
        else {
            panic!()
        };
        assert_eq!((tag.as_str(), kind, text.as_str()), ("a1", Kind::Ok, "it's (done"));
        assert_eq!(code[2].text(), "304,319:320");
        let flags = read_response(b"* OK [PERMANENTFLAGS (\\Deleted \\*)] Limited");
        assert!(matches!(flags, Response::Status { code, .. } if code[1].list().len() == 2));
        assert_eq!(read_response(b"+ idling"), Response::More("idling".into()));
    }

    #[test]
    fn nothing_that_a_server_says_breaks_it() {
        for text in [
            "",
            "*",
            "* ",
            "* (((",
            "* )))",
            "* {99}\r\nab",
            "* {",
            "* \"a",
            "a OK [",
            "* [",
            "* ](",
        ] {
            read_response(text.as_bytes());
        }
        read_response("(".repeat(100_000).as_bytes());
        let deep = format!("* {}", "(".repeat(100_000));
        read_response(deep.as_bytes());
    }
}
