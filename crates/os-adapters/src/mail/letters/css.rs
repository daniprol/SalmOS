//! Styles of a letter without anything that loads something, except for the pictures that it may show.

use cssparser::{ParseError, Parser, ToCss, Token};

/// Functions that load something, or did in old browsers. `url` is not among them.
const LOADERS: [&str; 9] = [
    "image-set",
    "-webkit-image-set",
    "image",
    "cross-fade",
    "-webkit-cross-fade",
    "element",
    "src",
    "expression",
    "paint",
];
/// Rules that load something. What belongs to them goes with them.
const LOADING_RULES: [&str; 5] = ["import", "font-face", "namespace", "charset", "-moz-document"];
const DEEPEST: u8 = 20;

/// The styles of a `style` attribute or a sheet, written new. `picture` gets every address and returns
/// the one to use, or `None` when it must not be loaded.
pub fn clean(css: &str, picture: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut parser = Parser::new(css);
    parser.set_nested_block_limit(DEEPEST);
    let mut cleaned = String::with_capacity(css.len());
    copy(&mut parser, picture, &mut cleaned);
    // In a page, this would end the styles.
    cleaned.replace("</", "<\\/").replace("<!", "<\\!")
}

fn copy(
    parser: &mut Parser,
    picture: &mut dyn FnMut(&str) -> Option<String>,
    cleaned: &mut String,
) {
    while let Ok(token) = parser.next_including_whitespace_and_comments() {
        let token = token.clone();
        match &token {
            Token::Comment(_) => cleaned.push(' '),
            Token::CDO | Token::CDC | Token::BadUrl(_) | Token::BadString(_) => {}
            Token::AtKeyword(name) if is_one_of(name, &LOADING_RULES) => skip_rule(parser),
            Token::UnquotedUrl(address) => write_picture(picture(address), cleaned),
            Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                let address = inside(parser, |inner| match inner.next() {
                    Ok(Token::QuotedString(address)) => Some(address.to_string()),
                    _ => None,
                });
                write_picture(address.flatten().and_then(|it| picture(&it)), cleaned);
            }
            Token::Function(name) if is_one_of(name, &LOADERS) => cleaned.push_str(" none "),
            Token::Function(_)
            | Token::ParenthesisBlock
            | Token::SquareBracketBlock
            | Token::CurlyBracketBlock => {
                *cleaned += &token.to_css_string();
                let written = cleaned.len();
                if inside(parser, |inner| copy(inner, picture, cleaned)).is_none() {
                    cleaned.truncate(written);
                }
                cleaned.push(match &token {
                    Token::SquareBracketBlock => ']',
                    Token::CurlyBracketBlock => '}',
                    _ => ')',
                });
            }
            Token::CloseParenthesis | Token::CloseSquareBracket | Token::CloseCurlyBracket => {}
            token => *cleaned += &token.to_css_string(),
        }
    }
}

/// Reads the block that starts here. `None` when it is too deep.
fn inside<T>(parser: &mut Parser, read: impl FnOnce(&mut Parser) -> T) -> Option<T> {
    let read = |inner: &mut Parser| {
        let result = read(inner);
        // What is left is no error for us.
        while inner.next().is_ok() {}
        Ok::<T, ParseError<()>>(result)
    };
    parser.parse_nested_block(read).ok()
}

fn is_one_of(name: &str, names: &[&str]) -> bool {
    names.iter().any(|it| name.eq_ignore_ascii_case(it))
}

fn write_picture(address: Option<String>, cleaned: &mut String) {
    *cleaned += &address.map_or(" none ".into(), |it| {
        format!("{} ", Token::UnquotedUrl(it.into()).to_css_string())
    });
}

/// Goes to the end of a rule: a semicolon, or its block.
fn skip_rule(parser: &mut Parser) {
    while let Ok(token) = parser.next() {
        if matches!(token, Token::Semicolon | Token::CurlyBracketBlock) {
            break;
        }
    }
}
