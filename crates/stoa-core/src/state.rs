use crate::Version;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Stoa,
    ByHand,
    Pacman,
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Installed {
    pub owner: Owner,
    pub version: Option<Version>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppState {
    Unavailable,
    NotInstalled,
    Current,
    UpdateAvailable,
    VersionUnknown,
    ManagedByPacman,
    InstalledElsewhere,
}

impl AppState {
    pub fn of(installed: Option<Installed>, latest: Version, available: bool) -> Self {
        let Some(installed) = installed else {
            return if available {
                Self::NotInstalled
            } else {
                Self::Unavailable
            };
        };
        match (installed.owner, installed.version) {
            (Owner::Pacman, _) => Self::ManagedByPacman,
            (Owner::Elsewhere, _) => Self::InstalledElsewhere,
            (_, None) => Self::VersionUnknown,
            (_, Some(version)) if version < latest && available => Self::UpdateAvailable,
            _ => Self::Current,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "Not available on this system",
            Self::NotInstalled => "Not installed",
            Self::Current => "Up to date",
            Self::UpdateAvailable => "Update available",
            Self::VersionUnknown => "Version unknown",
            Self::ManagedByPacman => "Managed by pacman",
            Self::InstalledElsewhere => "Installed outside Stoa",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::NotInstalled => "not-installed",
            Self::Current => "current",
            Self::UpdateAvailable => "update-available",
            Self::VersionUnknown => "version-unknown",
            Self::ManagedByPacman => "managed-by-pacman",
            Self::InstalledElsewhere => "installed-elsewhere",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(owner: Owner, version: Option<&str>) -> AppState {
        let version = version.map(|v| v.parse().unwrap());
        let latest = "0.10.0".parse().unwrap();
        AppState::of(Some(Installed { owner, version }), latest, true)
    }

    #[test]
    fn states() {
        let latest = "0.10.0".parse().unwrap();
        assert_eq!(AppState::of(None, latest, true), AppState::NotInstalled);
        assert_eq!(AppState::of(None, latest, false), AppState::Unavailable);
        assert_eq!(state(Owner::Stoa, Some("0.9.0")), AppState::UpdateAvailable);
        assert_eq!(state(Owner::Stoa, Some("0.10.0")), AppState::Current);
        assert_eq!(state(Owner::ByHand, Some("0.11.0")), AppState::Current);
        assert_eq!(state(Owner::ByHand, None), AppState::VersionUnknown);
        assert_eq!(
            state(Owner::Pacman, Some("0.9.0")),
            AppState::ManagedByPacman
        );
        assert_eq!(state(Owner::Elsewhere, None), AppState::InstalledElsewhere);
    }
}
