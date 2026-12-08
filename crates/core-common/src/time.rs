//! Time for files, the UI and other programs.

use std::time::{SystemTime, UNIX_EPOCH};

/// Unix time in ms (0 before 1970).
#[must_use]
pub fn unix_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn counts_from_1970() {
        let ms = Duration::from_millis(1500);
        assert_eq!(unix_ms(UNIX_EPOCH + ms), 1500);
        assert_eq!(unix_ms(UNIX_EPOCH - ms), 0);
    }
}
