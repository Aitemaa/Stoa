mod state;
mod text;
mod theme;

use std::{fmt, str::FromStr};

pub use state::{AppState, Installed, Owner};
pub use text::{ago, date, size};
pub use theme::{Palette, Rgba, ThemeMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidVersion;

impl fmt::Display for InvalidVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a version like 1.2.3")
    }
}

impl std::error::Error for InvalidVersion {}

impl FromStr for Version {
    type Err = InvalidVersion;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.split('.').map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            let padded = part.len() > 1 && part.starts_with('0');
            if !digits || padded {
                return Err(InvalidVersion);
            }
            part.parse().map_err(|_| InvalidVersion)
        });
        let mut next = || parts.next().unwrap_or(Err(InvalidVersion));
        let version = Version {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        if parts.next().is_some() {
            return Err(InvalidVersion);
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Version {
    pub fn find_in(text: &str) -> Option<Self> {
        text.split_whitespace()
            .find_map(|word| word.trim_start_matches('v').parse().ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numbers_not_text() {
        let old: Version = "0.9.9".parse().unwrap();
        let new: Version = "0.10.0".parse().unwrap();
        assert!(old < new);
        assert_eq!(new.to_string(), "0.10.0");
    }

    #[test]
    fn finds_the_version_in_what_an_app_prints() {
        let expected = "0.3.1".parse().ok();
        assert_eq!(Version::find_in("golem 0.3.1 (Golem Macro)\n"), expected);
        assert_eq!(Version::find_in("rhea v0.3.1"), expected);
        assert_eq!(Version::find_in("usage: rhea [options]"), None);
    }

    #[test]
    fn rejects_anything_else() {
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "1.2.3-beta",
            "1..3",
            "1.02.3",
            "1.2.+3",
            "99999999999.0.0",
        ] {
            assert_eq!(bad.parse::<Version>(), Err(InvalidVersion), "{bad}");
        }
    }
}
