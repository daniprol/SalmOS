//! Which installed fonts are good for which letters: the names of their files, the best one first.

use harfrust::{Script, unicode};

/// What a font is wanted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wanted {
    /// Pictures such as 👋, in colour if there is such a font.
    Emoji,
    /// The letters of a script. `COMMON` are signs, and `UNKNOWN` those with a private number.
    Letters(Script),
}

const EMOJI: &str =
    "applecoloremoji seguiemj notocoloremoji twemojimozilla twittercoloremoji joypixels symbola";

/// The fonts for a script.
pub struct Known {
    /// Families as in [`family`], with spaces between them.
    pub names: &'static str,
    /// Other fonts for the script have this in their names. It can be empty.
    pub word: &'static str,
    /// Without one of these fonts, any other that has the letter helps out.
    pub or_any: bool,
}

pub fn known(wanted: Wanted) -> Known {
    let Wanted::Letters(script) = wanted else {
        return Known { names: EMOJI, word: "emoji", or_any: false };
    };
    let (names, word) = match script {
        // The signs of terminals, which only have private numbers.
        Script::UNKNOWN => ("symbolsnerdfont symbolsnerdfontmono powerlinesymbols", "nerdfont"),
        Script::COMMON => (
            "applesymbols seguisym notosanssymbols notosanssymbols2 notosansmath dejavusans symbola",
            "symbols",
        ),
        Script::ARABIC => (
            "geezapro sfarabic segoeui tahoma arial notosansarabic notonaskharabic dejavusans",
            "arabic",
        ),
        Script::HEBREW => {
            ("arialhb sfhebrew segoeui arial notosanshebrew dejavusans freesans", "hebrew")
        }
        Script::THAI => ("thonburi leelawui leelawad tahoma notosansthai loma garuda", "thai"),
        Script::DEVANAGARI => (
            "kohinoor devanagarisangammn nirmala mangal notosansdevanagari lohitdevanagari freesans",
            "devanagari",
        ),
        // Japanese: `Line::script` also gives it for the Chinese characters among kana.
        Script::HIRAGANA => (
            "ヒラギノ角ゴシックw3 hiraginosansgb yugothm yugothr meiryo msgothic notosanscjk notosanscjkjp notosansjp \
             sourcehansans sourcehansansjp ipagothic ipag takaogothic vlgothic droidsansfallback",
            "japanese",
        ),
        Script::HAN | Script::BOPOMOFO => (
            "pingfang hiraginosansgb stheitilight msyh simsun msjh notosanscjk notosanscjksc notosanssc \
             sourcehansans sourcehansanssc sourcehansanscn wqymicrohei wqyzenhei droidsansfallback",
            "chinese",
        ),
        Script::HANGUL => (
            "applesdgothicneo malgun gulim notosanscjk notosanscjkkr notosanskr sourcehansans \
             sourcehansanskr nanumgothic droidsansfallback",
            "korean",
        ),
        Script::BENGALI => ("banglasangammn nirmala vrinda notosansbengali", "bengali"),
        Script::GURMUKHI => ("gurmukhimn nirmala raavi notosansgurmukhi", "gurmukhi"),
        Script::GUJARATI => ("gujaratisangammn nirmala shruti notosansgujarati", "gujarati"),
        Script::ORIYA => ("oriyasangammn nirmala kalinga notosansoriya", "oriya"),
        Script::TAMIL => ("tamilsangammn nirmala latha notosanstamil", "tamil"),
        Script::TELUGU => ("telugusangammn nirmala gautami notosanstelugu", "telugu"),
        Script::KANNADA => ("kannadasangammn nirmala tunga notosanskannada", "kannada"),
        Script::MALAYALAM => ("malayalamsangammn nirmala kartika notosansmalayalam", "malayalam"),
        Script::SINHALA => ("sinhalasangammn nirmala iskpota notosanssinhala", "sinhala"),
        Script::KHMER => ("khmersangammn leelawui notosanskhmer", "khmer"),
        Script::LAO => ("laosangammn leelawui notosanslao", "lao"),
        Script::MYANMAR => ("myanmarsangammn mmrtext notosansmyanmar", "myanmar"),
        Script::TIBETAN => ("kailasa himalaya notoseriftibetan", "tibetan"),
        Script::ETHIOPIC => ("kefa ebrima nyala notosansethiopic", "ethiopic"),
        Script::GEORGIAN => ("sfgeorgian segoeui sylfaen notosansgeorgian dejavusans", "georgian"),
        Script::ARMENIAN => ("sfarmenian segoeui sylfaen notosansarmenian dejavusans", "armenian"),
        _ => ("", ""),
    };
    Known { names, word, or_any: script != Script::UNKNOWN }
}

/// The script of a letter, if it says one: spaces, signs and accents go with any.
pub fn script_of(letter: char) -> Option<Script> {
    match unicode::script(letter as u32) {
        Script::COMMON | Script::INHERITED | Script::UNKNOWN => None,
        script => Some(script),
    }
}

/// Which language a script is shaped for, where it makes a difference: the same Chinese character is not
/// drawn in the same way everywhere.
pub fn language_of(wanted: Wanted) -> Option<&'static str> {
    match wanted {
        Wanted::Letters(Script::HAN) => Some("zh-hans"),
        Wanted::Letters(Script::HIRAGANA) => Some("ja"),
        Wanted::Letters(Script::HANGUL) => Some("ko"),
        _ => None,
    }
}

/// The name of a file as it is in [`Known`]: small letters without signs, and without what the usual form of
/// a font is called, such as `NotoSansThai-Regular`.
pub fn family(stem: &str) -> String {
    let name = stem.split('[').next().unwrap_or_default();
    let name: String = name
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let usual = ["regular", "variable", "vf"];
    usual.iter().find_map(|end| name.strip_suffix(end)).map(str::to_string).unwrap_or(name)
}

/// If a family is bold, slanted or otherwise not for plain text.
pub fn is_special(family: &str) -> bool {
    let words =
        "bold italic oblique black light thin medium heavy condensed serif mono display unifont";
    words.split(' ').any(|word| family.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_become_families() {
        let names =
            ["NotoSansCJK-Regular", "NotoSansThai[wdth,wght]", "wqy-zenhei", "NotoSans-Bold"];
        let families = ["notosanscjk", "notosansthai", "wqyzenhei", "notosansbold"];
        assert_eq!(names.map(family), families);
        assert!(is_special("notosansbold") && !is_special("notosanscjk"));
    }

    #[test]
    fn only_letters_say_a_script() {
        assert_eq!(script_of('ש'), Some(Script::HEBREW));
        assert_eq!([' ', '\u{301}', '\u{e0a0}'].map(script_of), [None; 3]);
    }
}
