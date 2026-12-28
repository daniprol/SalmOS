//! The dictionaries, and how words are spelled.
//!
//! All of them are packages from the registry of npm, in the format of Hunspell. Those whose licence allows it are a
//! part of the program, exactly as they were published, with their licences in them. The others are GPL, so SalmOS
//! doesn't give them out. The person can download them, and [`Package::sha512`] makes sure that it is the version that
//! was tried here. See `dictionaries/licenses/README.md`.
//!
//! English has two, American and British. A word that one of them has is right.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::digest::{SHA512, digest};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use flate2::read::GzDecoder;
use os_core::{Dictionary, Language, OsError, Speller, tr, tr_with};

use crate::package::{ask, content};

const SITE: &str = "registry.npmjs.org";
/// More than any of them has when it is unpacked.
const MOST_BYTES: u64 = 16 * 1024 * 1024;
const MOST_SUGGESTIONS: usize = 5;

struct Package {
    language: Language,
    name: &'static str,
    version: &'static str,
    licence: &'static str,
    kilobytes: u32,
    /// As the registry writes it.
    sha512: &'static str,
    /// Only for those that come with SalmOS.
    bytes: Option<&'static [u8]>,
}

static PACKAGES: &[Package] = &[
    Package {
        language: Language::English,
        name: "dictionary-en",
        version: "4.0.0",
        licence: "MIT AND BSD",
        kilobytes: 203,
        sha512: "3NHnE1uq33ZE/CIwaZ6gqxa4BnglHnxeAcTM0GJ7cmtRGcvX9InMK/IqLtYcUMFCUpUNgybH+DzkqdgAo3F1zg==",
        bytes: Some(include_bytes!("../dictionaries/dictionary-en-4.0.0.tgz")),
    },
    Package {
        language: Language::English,
        name: "dictionary-en-gb",
        version: "3.0.0",
        licence: "MIT AND BSD",
        kilobytes: 198,
        sha512: "gU/dwC9xGYPh/0CCcmGNXO8OwSgOySAqevcSXxADCsgUD+tr6OJ52u7XaC7No7dNssvdUSfVjkzcqLrRZq3kPA==",
        bytes: Some(include_bytes!("../dictionaries/dictionary-en-gb-3.0.0.tgz")),
    },
    Package {
        language: Language::Spanish,
        name: "dictionary-es",
        version: "4.0.0",
        licence: "MPL-1.1",
        kilobytes: 237,
        sha512: "8J3IYdaHYmkojxqhB+DneQpek6N/s3MwbVk3bPNGQSTBT5kxJtmbuiT0LSDP0Al6K9Vevo1sjspG8AGP9Yvxiw==",
        bytes: Some(include_bytes!("../dictionaries/dictionary-es-4.0.0.tgz")),
    },
    Package {
        language: Language::French,
        name: "dictionary-fr",
        version: "3.0.0",
        licence: "MPL-2.0",
        kilobytes: 343,
        sha512: "fhDRX1cRyHPA69GJg8R4XgNYgSQvbNHj3kr5UqvEG1OS5pJqH6P3GbO7wpTCwvr5KMQ0NxGIsXps9P5NyXRVEg==",
        bytes: Some(include_bytes!("../dictionaries/dictionary-fr-3.0.0.tgz")),
    },
    Package {
        language: Language::Portuguese,
        name: "dictionary-pt-pt",
        version: "2.0.0",
        licence: "MPL-1.1",
        kilobytes: 234,
        sha512: "N44fxg2uDhF71Ql20zpe6BpdMlVkOT7oyjltuOhRwb2mx2SX3CJ/lqUE6+/HKZdqaxggqNbM/qv02a+Sa1XQiA==",
        bytes: Some(include_bytes!("../dictionaries/dictionary-pt-pt-2.0.0.tgz")),
    },
    Package {
        language: Language::Italian,
        name: "dictionary-it",
        version: "2.0.0",
        licence: "GPL-3.0",
        kilobytes: 375,
        sha512: "klTygBjKRYKEeDmqLfDpI9eDCj334TQhbq2zExKREV4CMPiUsnXnO/0CGMTiRTRL+Wk+qXd0fKfEZbgw+gnjHw==",
        bytes: None,
    },
    Package {
        language: Language::German,
        name: "dictionary-de",
        version: "3.0.0",
        licence: "GPL-2.0 OR GPL-3.0",
        kilobytes: 342,
        sha512: "0Xbq+YpWTscAL1e18aPPaqfG4goC2o9T595L/54v2OvOPC0/TJFFlclYanxuUoK73wutM5f9EgSuWGkvQXlOXw==",
        bytes: None,
    },
    Package {
        language: Language::Galician,
        name: "dictionary-gl",
        version: "3.0.0",
        licence: "GPL-3.0",
        kilobytes: 1755,
        sha512: "6eTiIZLq5AQu87potynhkiUZAcmJLG7QgG51fyzPNZWBRrv45b2hld0BPnmwvvdzeNRi7PXQJjxRD+br0Z1DcA==",
        bytes: None,
    },
];

type Loaded = Mutex<HashMap<&'static str, Arc<Vec<spellbook::Dictionary>>>>;

/// Keeps what the person downloads in `folder`.
pub fn connect(folder: PathBuf) -> Speller {
    let folder = Arc::new(folder);
    let loaded = Arc::new(Loaded::default());
    let (about, get) = (folder.clone(), folder.clone());
    let (check_in, checked) = (folder.clone(), loaded.clone());
    Speller {
        about: Arc::new(move |language| package_of(language).about(&about)),
        get: Arc::new(move |language| {
            let package = package_of(language);
            package.keep(&get, &content(ask(&package.address())?, MOST_BYTES)?)
        }),
        check: Arc::new(move |language, words| {
            let dictionaries = load(&checked, language, &check_in)?;
            let is_wrong = |word: &&String| !dictionaries.iter().any(|it| it.check(word));
            Ok(words.iter().filter(is_wrong).cloned().collect())
        }),
        suggest: Arc::new(move |language, word| {
            let dictionaries = load(&loaded, language, &folder)?;
            Ok(in_turns(dictionaries.iter().map(|it| {
                let mut suggestions = Vec::new();
                it.suggest(word, &mut suggestions);
                suggestions
            })))
        }),
    }
}

fn packages_of(language: Language) -> impl Iterator<Item = &'static Package> {
    PACKAGES.iter().filter(move |package| package.language == language)
}

/// The one that the person sees and gets. A second one of the same language is always here.
fn package_of(language: Language) -> &'static Package {
    packages_of(language).next().unwrap_or(&PACKAGES[0])
}

/// The best of each list first, and none twice.
fn in_turns(lists: impl Iterator<Item = Vec<String>>) -> Vec<String> {
    let lists: Vec<Vec<String>> = lists.collect();
    let mut all: Vec<String> = Vec::new();
    for at in 0..MOST_SUGGESTIONS {
        for word in lists.iter().filter_map(|list| list.get(at)) {
            if !all.contains(word) {
                all.push(word.clone());
            }
        }
    }
    all.truncate(MOST_SUGGESTIONS);
    all
}

/// The dictionaries of a language. They are read once, and a second thread waits for that.
fn load(
    loaded: &Loaded,
    language: Language,
    folder: &Path,
) -> Result<Arc<Vec<spellbook::Dictionary>>, OsError> {
    let mut loaded = loaded.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(dictionaries) = loaded.get(language.code()) {
        return Ok(dictionaries.clone());
    }
    let read = packages_of(language).map(|package| package.read(folder));
    let dictionaries = Arc::new(read.collect::<Result<Vec<_>, _>>()?);
    loaded.insert(language.code(), dictionaries.clone());
    Ok(dictionaries)
}

impl Package {
    fn address(&self) -> String {
        let Package { name, version, .. } = self;
        format!("https://{SITE}/{name}/-/{name}-{version}.tgz")
    }

    fn path(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}-{}.tgz", self.name, self.version))
    }

    fn about(&self, folder: &Path) -> Dictionary {
        Dictionary {
            language: self.language,
            name: self.language.name().into(),
            is_here: self.bytes.is_some() || self.path(folder).is_file(),
            kilobytes: self.kilobytes,
            licence: self.licence.into(),
            site: SITE.into(),
        }
    }

    fn is_right(&self, bytes: &[u8]) -> bool {
        STANDARD.encode(digest(&SHA512, bytes)) == self.sha512
    }

    /// Only the version that was tried here gets into the folder, and always as a whole.
    fn keep(&self, folder: &Path, bytes: &[u8]) -> Result<(), OsError> {
        if !self.is_right(bytes) {
            let text = tr("this is not the dictionary that SalmOS knows, so it was not kept");
            return Err(OsError::Web(text.into()));
        }
        let path = self.path(folder);
        let part = path.with_extension("part");
        let kept = fs::create_dir_all(folder)
            .and_then(|()| fs::write(&part, bytes))
            .and_then(|()| fs::rename(&part, &path));
        kept.map_err(|error| OsError::File(format!("{}: {error}", path.display())))
    }

    fn read(&self, folder: &Path) -> Result<spellbook::Dictionary, OsError> {
        let unusable = |error: String| {
            let values: [(&str, &dyn std::fmt::Display); 2] =
                [("language", &self.language.name()), ("error", &error)];
            OsError::File(tr_with("can't use the dictionary for {language}: {error}", &values))
        };
        let kept;
        let bytes = match self.bytes {
            Some(bytes) => bytes,
            None => {
                let path = self.path(folder);
                kept = fs::read(&path).map_err(|error| unusable(error.to_string()))?;
                if !self.is_right(&kept) {
                    // Then it can be downloaded again.
                    let removed = fs::remove_file(&path);
                    let error = removed.err().map(|it| it.to_string());
                    return Err(unusable(
                        error.unwrap_or_else(|| tr("the file is damaged").into()),
                    ));
                }
                &kept
            }
        };
        let (affixes, mut words) = unpacked(bytes).map_err(&unusable)?;
        if self.language == Language::Galician {
            // The one mistake in it, in the word `tumbar`. Without this, nothing of it can be read.
            words = words.replacen("/200,201,220,221,2iñer30,231 ", "/200,201,220,221,230,231 ", 1);
        }
        spellbook::Dictionary::new(&affixes, &words).map_err(|error| unusable(error.to_string()))
    }
}

/// The two files of a dictionary in its package, an archive as `tar` makes it.
fn unpacked(package: &[u8]) -> Result<(String, String), String> {
    const BLOCK: usize = 512;
    let mut archive = Vec::new();
    let read = GzDecoder::new(package).take(MOST_BYTES).read_to_end(&mut archive);
    read.map_err(|error| error.to_string())?;
    let (mut affixes, mut words) = (None, None);
    let mut rest = &archive[..];
    while let Some((head, after)) = rest.split_at_checked(BLOCK) {
        let field = |place: std::ops::Range<usize>| {
            let text = head[place].split(|it| *it == 0).next().unwrap_or_default();
            String::from_utf8_lossy(text).trim().to_string()
        };
        // Two empty blocks are the end.
        let Ok(size) = usize::from_str_radix(&field(124..136), 8) else { break };
        let Some(file) = after.get(..size) else { break };
        let text = || String::from_utf8_lossy(file).into_owned();
        match &*field(0..100) {
            "package/index.aff" => affixes = Some(text()),
            "package/index.dic" => words = Some(text()),
            _ => {}
        }
        rest = after.get(size.next_multiple_of(BLOCK)..).unwrap_or_default();
    }
    affixes.zip(words).ok_or_else(|| "it has no words".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speller() -> (tempfile::TempDir, Speller) {
        let folder = tempfile::tempdir().unwrap();
        let speller = connect(folder.path().join("dictionaries"));
        (folder, speller)
    }

    #[test]
    fn four_languages_are_there_from_the_beginning() {
        let (_folder, speller) = speller();
        for (language, words, wrong, meant) in [
            (Language::English, ["don't", "Houses", "hosues"], "hosues", "houses"),
            (Language::Spanish, ["camiones", "señor", "camoines"], "camoines", "camiones"),
            (Language::French, ["l'homme", "chevaux", "chevuax"], "chevuax", "chevaux"),
            (Language::Portuguese, ["ficheiros", "coração", "fichieros"], "fichieros", "ficheiros"),
        ] {
            assert!((speller.about)(language).is_here);
            for package in packages_of(language) {
                assert!(package.bytes.is_some_and(|it| package.is_right(it)), "{}", package.name);
            }
            assert_eq!((speller.check)(language, &words.map(String::from)).unwrap(), [wrong]);
            let suggestions = (speller.suggest)(language, wrong).unwrap();
            assert!(suggestions.contains(&meant.to_string()), "{suggestions:?}");
        }
    }

    #[test]
    fn british_and_american_english_are_both_right() {
        let (_folder, speller) = speller();
        let words = ["colour", "color", "organise", "organize", "neighbours", "centre", "colur"];
        assert_eq!(
            (speller.check)(Language::English, &words.map(String::from)).unwrap(),
            ["colur"]
        );
        let suggestions = (speller.suggest)(Language::English, "colur").unwrap();
        assert!(["colour", "color"].iter().all(|it| suggestions.iter().any(|word| word == it)));
        assert!(suggestions.len() <= MOST_SUGGESTIONS);
    }

    #[test]
    fn a_download_is_kept_only_when_it_is_the_right_one() {
        let (folder, speller) = speller();
        let folder = folder.path().join("dictionaries");
        let about = (speller.about)(Language::German);
        assert_eq!((about.is_here, &*about.name, about.kilobytes), (false, "Deutsch", 342));
        let german = package_of(Language::German);
        assert_eq!(
            german.address(),
            "https://registry.npmjs.org/dictionary-de/-/dictionary-de-3.0.0.tgz"
        );
        assert!(german.keep(&folder, b"something else").is_err());
        assert!(!folder.exists());

        // One that was damaged later goes away, so that the person can get it again.
        fs::create_dir_all(&folder).unwrap();
        fs::write(german.path(&folder), b"half").unwrap();
        assert!((speller.about)(Language::German).is_here);
        assert!((speller.check)(Language::German, &["Haus".into()]).is_err());
        assert!(!(speller.about)(Language::German).is_here);
    }

    #[test]
    fn what_is_no_package_is_an_error() {
        assert!(unpacked(b"no archive").is_err());
        assert!(unpacked(&[]).is_err());
    }
}
