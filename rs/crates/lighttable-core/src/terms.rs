//! How long things stay, and how much there may be.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Error, Result, Timestamp};

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;
/// Links for programs, always.
pub const LINK_LIFETIME: Duration = Duration::from_secs(HOUR);
/// A version nobody completed. Longer than a link lives, so a link never points at nothing.
pub const DRAFT_LIFETIME: Duration = Duration::from_secs(2 * HOUR);

/// What an admin sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Terms {
    /// Hours an artifact of agents stays while no person can open it.
    pub private_hours: u32,
    /// Days every other artifact stays, and how far ahead its end can be moved.
    pub shared_days: u32,
    /// Days an old version stays after it was replaced.
    pub version_days: u32,
}

impl Terms {
    pub fn check(&self) -> Result<()> {
        let is_valid = (1..=720).contains(&self.private_hours)
            && (1..=3650).contains(&self.shared_days)
            && self.version_days <= 3650;
        if is_valid {
            return Ok(());
        }
        Err(Error::invalid(
            "Private artifacts stay 1 to 720 hours, others 1 to 3650 days, old versions 0 to 3650 days.",
        ))
    }

    /// The longest an artifact may stay from now on.
    pub fn longest(&self, is_open_to_people: bool) -> Duration {
        let seconds = if is_open_to_people {
            u64::from(self.shared_days) * DAY
        } else {
            u64::from(self.private_hours) * HOUR
        };
        Duration::from_secs(seconds)
    }

    /// When an artifact ends that is to stay for `hours`, or as long as possible.
    pub fn end(&self, now: Timestamp, is_open_to_people: bool, hours: Option<u32>) -> Timestamp {
        let longest = self.longest(is_open_to_people);
        let wanted = hours.map(|hours| Duration::from_secs(u64::from(hours) * HOUR));
        now + wanted.map_or(longest, |wanted| wanted.min(longest))
    }

    pub fn version_lifetime(&self) -> Duration {
        Duration::from_secs(u64::from(self.version_days) * DAY)
    }
}

/// How much there may be; the configuration sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Limits {
    pub file_bytes: u64,
    pub artifact_bytes: u64,
    pub files: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERMS: Terms = Terms {
        private_hours: 24,
        shared_days: 90,
        version_days: 30,
    };

    #[test]
    fn nothing_stays_longer_than_the_terms_say() {
        let now = Timestamp::now();
        let after = |hours: u64| now + Duration::from_secs(hours * HOUR);
        assert_eq!(TERMS.end(now, true, None), after(90 * 24));
        assert_eq!(TERMS.end(now, true, Some(24)), after(24));
        assert_eq!(TERMS.end(now, true, Some(u32::MAX)), after(90 * 24));
        assert_eq!(TERMS.end(now, false, Some(48)), after(24));
    }

    #[test]
    fn terms_have_sensible_borders() {
        assert!(TERMS.check().is_ok());
        assert!(
            Terms {
                private_hours: 0,
                ..TERMS
            }
            .check()
            .is_err()
        );
        assert!(
            Terms {
                shared_days: 4000,
                ..TERMS
            }
            .check()
            .is_err()
        );
        assert!(
            Terms {
                version_days: 0,
                ..TERMS
            }
            .check()
            .is_ok()
        );
    }
}
