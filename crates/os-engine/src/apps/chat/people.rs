//! Who is in a channel, and what a server says about names: which signs stand for which rights, and
//! which letters are the same.

/// Somebody in a channel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Person {
    pub nick: String,
    /// The signs of their rights there, the highest one first, such as `@+`.
    pub signs: String,
}

/// What the server said about itself in `005`. Until then it is what nearly all of them have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Traits {
    /// The mode and the sign of each right, the highest one first.
    pub rights: Vec<(char, char)>,
    /// What the name of a channel begins with.
    channel_signs: String,
    /// Channel modes that always have a value, and those that only have one when they are set.
    with_value: String,
    with_value_when_set: String,
    /// `{` is the small letter of `[`, and so on.
    has_old_letters: bool,
    /// `LIST >4` works.
    pub can_ask_for_size: bool,
}

impl Default for Traits {
    fn default() -> Self {
        Traits {
            rights: vec![('q', '~'), ('a', '&'), ('o', '@'), ('h', '%'), ('v', '+')],
            channel_signs: "#&".into(),
            with_value: "beIk".into(),
            with_value_when_set: "l".into(),
            has_old_letters: true,
            can_ask_for_size: false,
        }
    }
}

impl Traits {
    /// One word of `005`, such as `CASEMAPPING=ascii`.
    pub fn learn(&mut self, word: &str) {
        let (name, value) = word.split_once('=').unwrap_or((word, ""));
        match name {
            "PREFIX" => {
                if let Some((modes, signs)) =
                    value.strip_prefix('(').and_then(|it| it.split_once(')'))
                {
                    self.rights = modes.chars().zip(signs.chars()).collect();
                }
            }
            "CHANTYPES" if !value.is_empty() => self.channel_signs = value.into(),
            "CHANMODES" => {
                let mut kinds = value.split(',').map(String::from);
                let always = [kinds.next(), kinds.next()].into_iter().flatten().collect();
                (self.with_value, self.with_value_when_set) =
                    (always, kinds.next().unwrap_or_default());
            }
            "CASEMAPPING" => self.has_old_letters = value.starts_with("rfc1459"),
            "ELIST" => self.can_ask_for_size = value.contains(['U', 'u']),
            _ => {}
        }
    }

    /// The name in the form that is the same for the same person or channel.
    pub fn fold(&self, name: &str) -> String {
        let small = |it: char| match it {
            '[' if self.has_old_letters => '{',
            ']' if self.has_old_letters => '}',
            '\\' if self.has_old_letters => '|',
            '~' if self.has_old_letters => '^',
            it => it.to_ascii_lowercase(),
        };
        name.chars().map(small).collect()
    }

    pub fn is_same(&self, one: &str, other: &str) -> bool {
        self.fold(one) == self.fold(other)
    }

    pub fn is_channel(&self, name: &str) -> bool {
        name.starts_with(|it| self.channel_signs.contains(it))
    }

    /// `#salmos` for `@#salmos`, which only those with a right see.
    pub fn without_signs<'a>(&self, name: &'a str) -> &'a str {
        let bare = name.trim_start_matches(|it| self.rights.iter().any(|(_, sign)| *sign == it));
        if self.is_channel(bare) { bare } else { name }
    }

    /// Reads `@+ana` and `ana!user@host`.
    pub fn person(&self, name: &str) -> Person {
        let is_sign = |it: char| self.rights.iter().any(|(_, sign)| *sign == it);
        let start = name.find(|it| !is_sign(it)).unwrap_or(name.len());
        let (signs, nick) = name.split_at(start);
        let nick = nick.split('!').next().unwrap_or_default();
        Person { nick: nick.into(), signs: signs.into() }
    }

    /// Whether a mode of a channel has a value.
    pub fn has_value(&self, mode: char, is_set: bool) -> bool {
        self.sign_of(mode).is_some()
            || self.with_value.contains(mode)
            || is_set && self.with_value_when_set.contains(mode)
    }

    pub fn sign_of(&self, mode: char) -> Option<char> {
        self.rights.iter().find(|(known, _)| *known == mode).map(|(_, sign)| *sign)
    }

    /// Gives somebody a right, or takes it.
    pub fn change(&self, person: &mut Person, sign: char, is_set: bool) {
        let had = std::mem::take(&mut person.signs);
        let has = |it: &char| if *it == sign { is_set } else { had.contains(*it) };
        person.signs = self.rights.iter().map(|(_, sign)| *sign).filter(has).collect();
    }

    /// The people with the most rights first, and then by their names.
    pub fn sort(&self, people: &mut [Person]) {
        people.sort_by_cached_key(|person| (self.rank(person), self.fold(&person.nick)));
    }

    fn rank(&self, person: &Person) -> usize {
        let highest = person.signs.chars().next();
        let place = self.rights.iter().position(|(_, sign)| Some(*sign) == highest);
        place.unwrap_or(self.rights.len())
    }
}

/// The same person always gets the same color, in every channel.
pub fn tone(folded: &str) -> u32 {
    let mix = |sum: u32, byte: u8| (sum ^ u32::from(byte)).wrapping_mul(16_777_619);
    folded.bytes().fold(2_166_136_261, mix) >> 16
}

/// The programs of a network that look after nicks and channels. What people tell them can have a
/// password in it.
pub fn is_service(nick: &str) -> bool {
    let nick = nick.split('@').next().unwrap_or_default().to_ascii_lowercase();
    ["nickserv", "chanserv", "memoserv", "operserv", "nick", "chan", "x", "q"]
        .contains(&nick.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_says_what_its_names_mean() {
        let mut traits = Traits::default();
        assert!(traits.is_same("Ana[1]", "ana{1}"));
        for word in ["CASEMAPPING=ascii", "PREFIX=(ov)@+", "CHANTYPES=#", "CHANMODES=eb,k,l,imnt"] {
            traits.learn(word);
        }
        assert!(!traits.is_same("Ana[1]", "ana{1}"));
        assert!(traits.is_channel("#a") && !traits.is_channel("&a"));
        assert_eq!(traits.without_signs("@#a"), "#a");
        assert_eq!(traits.without_signs("+ana"), "+ana");
        let has = |mode, is_set| traits.has_value(mode, is_set);
        assert_eq!((has('b', false), has('l', true), has('l', false)), (true, true, false));
        assert_eq!((has('o', false), has('n', true)), (true, false));
    }

    #[test]
    fn those_with_rights_come_first() {
        let traits = Traits::default();
        let names = ["zoe", "Ana", "+pau", "@+luis!l@host", "bea"];
        let mut people: Vec<Person> = names.iter().map(|name| traits.person(name)).collect();
        traits.change(&mut people[4], 'v', true);
        traits.change(&mut people[4], '+', true);
        traits.change(&mut people[4], '@', true);
        traits.change(&mut people[4], '+', false);
        traits.sort(&mut people);
        let shown: Vec<String> =
            people.iter().map(|it| format!("{}{}", it.signs, it.nick)).collect();
        assert_eq!(shown, ["@bea", "@+luis", "+pau", "Ana", "zoe"]);
    }
}
