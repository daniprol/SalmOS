//! The number of a SalmOS, such as `0.7.0`. Two computers that work together can have different ones.

use std::fmt;
use std::str::FromStr;

use crate::error::OsError;

/// Later versions are greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Version {
    /// The one of this program.
    pub fn own() -> Self {
        env!("CARGO_PKG_VERSION").parse().unwrap_or(Version { major: 0, minor: 0, patch: 0 })
    }
}

/// `0.7` is the same as `0.7.0`.
impl FromStr for Version {
    type Err = OsError;

    fn from_str(text: &str) -> Result<Self, OsError> {
        let invalid = || OsError::Invalid(format!("`{text}` is not a version such as 0.7"));
        let mut parts = text.split('.');
        // `parse` alone would also take `+7`.
        let mut next = || match parts.next() {
            None => Ok(None),
            Some(part) if part.bytes().all(|byte| byte.is_ascii_digit()) => {
                part.parse().map(Some).map_err(|_| invalid())
            }
            Some(_) => Err(invalid()),
        };
        let major = next()?.ok_or_else(invalid)?;
        let minor = next()?.ok_or_else(invalid)?;
        let patch = next()?.unwrap_or(0);
        if next()?.is_some() {
            return Err(invalid());
        }
        Ok(Version { major, minor, patch })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_numbers_and_nothing_else() {
        let version = |text: &str| text.parse::<Version>().ok();
        assert_eq!(version("0.7"), version("0.7.0"));
        assert!(version("0.10") > version("0.9.3"));
        assert_eq!(version("1.2.3").unwrap().to_string(), "1.2.3");
        assert!(Version::own() >= version("0.6").unwrap());
        for wrong in ["", "7", "0.7.0.1", "0.+7", "0.7-beta", "9. Click here", "0.99999999999"] {
            assert_eq!(version(wrong), None, "{wrong}");
        }
    }
}
