//! Pass or fail for the measuring test.

/// The measured amount may differ from the real one by this much.
pub const LIMIT_PERCENT: f64 = 3.0;

/// One line of the result: an amount that should have landed in a column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub test: String,
    /// `home` or `internet`.
    pub column: &'static str,
    /// `up` or `down`.
    pub direction: &'static str,
    pub expected: u64,
    pub measured: u64,
    /// The size of the transfer, used when nothing was expected.
    pub transfer: u64,
}

impl Check {
    /// The difference as a percentage of what was expected, or of the whole
    /// transfer when nothing should have landed here.
    pub fn error_percent(&self) -> f64 {
        let base = if self.expected > 0 {
            self.expected
        } else {
            self.transfer.max(1)
        };
        (self.measured as f64 - self.expected as f64) / base as f64 * 100.0
    }

    pub fn passed(&self) -> bool {
        self.transfer > 0 && self.error_percent().abs() <= LIMIT_PERCENT
    }

    pub fn line(&self) -> String {
        format!(
            "{}  {:<22} {:<8} {:<4} expected {:>11}  measured {:>11}  error {:+.2}%",
            if self.passed() { "PASS" } else { "FAIL" },
            self.test,
            self.column,
            self.direction,
            self.expected,
            self.measured,
            self.error_percent(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(expected: u64, measured: u64, transfer: u64) -> Check {
        Check {
            test: "t".into(),
            column: "home",
            direction: "down",
            expected,
            measured,
            transfer,
        }
    }

    #[test]
    fn three_percent() {
        assert!(check(1000, 1030, 1000).passed());
        assert!(check(1000, 970, 1000).passed());
        assert!(!check(1000, 1031, 1000).passed());
        assert!(!check(1000, 969, 1000).passed());
        assert!(!check(1000, 0, 1000).passed());
    }

    #[test]
    fn nothing_expected() {
        assert!(check(0, 0, 1000).passed());
        assert!(check(0, 30, 1000).passed());
        assert!(!check(0, 31, 1000).passed());
        // A transfer that moved nothing proves nothing.
        assert!(!check(0, 0, 0).passed());
    }
}
