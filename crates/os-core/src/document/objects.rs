//! Things in an office file that are no text, such as a picture. In a line each of them is one letter that no text has,
//! so somebody can write around it, delete it, or move it to another place, and it is always clear which one it is.

/// The first of these letters. All are in a part of Unicode where everybody can give letters a meaning.
const FIRST: u32 = 0xf_0000;
/// So many of each kind fit in one document.
const OF_KIND: u32 = 0x2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Object {
    Picture,
    /// The small number of a footnote or an endnote.
    Note,
    Equation,
    PageBreak,
    /// A table in a cell of another one.
    Table,
    Other,
}

const KINDS: [Object; 6] = [
    Object::Picture,
    Object::Note,
    Object::Equation,
    Object::PageBreak,
    Object::Table,
    Object::Other,
];

impl Object {
    /// The letter for one of them, which counts from 0. `None` when there are too many.
    pub fn letter(self, number: usize) -> Option<char> {
        let kind = KINDS.iter().position(|kind| *kind == self)? as u32;
        let number = u32::try_from(number).ok().filter(|number| *number < OF_KIND)?;
        char::from_u32(FIRST + kind * OF_KIND + number)
    }

    /// What a letter stands for. `None` when it is only a letter.
    pub fn of(letter: char) -> Option<Self> {
        Self::with_number(letter).map(|(object, _)| object)
    }

    /// The same with its number among those of its kind, from 0.
    pub fn with_number(letter: char) -> Option<(Self, u32)> {
        let place = u32::from(letter).checked_sub(FIRST)?;
        let object = KINDS.get((place / OF_KIND) as usize)?;
        Some((*object, place % OF_KIND))
    }

    /// The letter for words such as `picture 1`, which count from 1.
    pub fn named(words: &str) -> Option<char> {
        let (name, number) = words.rsplit_once(' ')?;
        let object = KINDS.iter().find(|kind| kind.name() == name)?;
        object.letter(number.parse::<usize>().ok()?.checked_sub(1)?)
    }

    /// Its name for whoever only knows texts.
    pub fn name(self) -> &'static str {
        match self {
            Object::Picture => "picture",
            Object::Note => "note",
            Object::Equation => "equation",
            Object::PageBreak => "page break",
            Object::Table => "table",
            Object::Other => "object",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_has_its_own_letter() {
        for kind in KINDS {
            assert_eq!(Object::of(kind.letter(0).unwrap()), Some(kind));
            assert_eq!(Object::of(kind.letter(0x1fff).unwrap()), Some(kind));
            assert_eq!(kind.letter(0x2000), None);
        }
        assert_eq!(['a', '\u{e000}', '\u{fffff}'].map(Object::of), [None; 3]);
    }
}
