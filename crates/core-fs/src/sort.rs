//! Natural sort for file names: `file2` before `file10`, case doesn't matter.

use std::cmp::Ordering;

/// Compares two names the way people expect: runs of digits compare by value,
/// letters compare without case. Equal-looking names fall back to a plain
/// byte compare so the order is always stable (`A` before `a`).
///
/// Letters outside ASCII sort by code point (no locale tables, no extra
/// dependency), still without case.
#[must_use]
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    NaturalKey::new(a).cmp(&NaturalKey::new(b))
}

/// Precomputed sort key for [`natural_cmp`]. Sorting with cached keys
/// (`sort_by_cached_key`) prepares each name once; comparing two keys is a plain
/// byte compare: a 10k-entry folder sorts in a few ms.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NaturalKey {
    /// The lowercase name with each run of digits as [`NUMBER`], its length without
    /// leading zeros, its digits: a longer number is bigger, also beyond u64.
    /// Other text stays as it is (UTF-8 bytes sort in code point order).
    order: Vec<u8>,
    /// Decides between names that look equal. Must stay the last field.
    raw: String,
}

/// Starts a number in a key. A digit, so that numbers sort after punctuation
/// (`.env`) and before letters.
const NUMBER: u8 = b'0';

impl NaturalKey {
    /// Builds the key for `name`.
    #[must_use]
    pub fn new(name: &str) -> Self {
        let lower = name.to_lowercase();
        let mut order = Vec::with_capacity(lower.len() + size_of::<usize>() + 1);
        for chunk in lower
            .as_bytes()
            .chunk_by(|a, b| a.is_ascii_digit() == b.is_ascii_digit())
        {
            if chunk[0].is_ascii_digit() {
                let zeros = chunk.iter().take_while(|digit| **digit == b'0').count();
                let digits = &chunk[zeros..];
                order.push(NUMBER);
                order.extend(digits.len().to_be_bytes());
                order.extend(digits);
            } else {
                order.extend(chunk);
            }
        }
        Self {
            order,
            raw: name.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut list: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        list.sort_by(|a, b| natural_cmp(a, b));
        list
    }

    #[test]
    fn numbers_compare_by_value() {
        assert_eq!(
            sorted(&["file10", "file2", "file1"]),
            ["file1", "file2", "file10"]
        );
    }

    #[test]
    fn case_is_ignored_but_order_is_stable() {
        assert_eq!(
            sorted(&["b.ts", "README.md", "a.ts"]),
            ["a.ts", "b.ts", "README.md"]
        );
        assert_eq!(sorted(&["a", "A"]), ["A", "a"]);
    }

    #[test]
    fn leading_zeros_and_huge_numbers() {
        assert_eq!(sorted(&["v010", "v9", "v0011"]), ["v9", "v010", "v0011"]);
        assert_eq!(
            sorted(&["n99999999999999999999999", "n2"]),
            ["n2", "n99999999999999999999999"]
        );
    }

    #[test]
    fn punctuation_then_digits_then_letters() {
        assert_eq!(
            sorted(&["a", "1", "ab", ".env", "_x"]),
            [".env", "1", "_x", "a", "ab"]
        );
    }

    #[test]
    fn a_name_comes_before_the_same_name_with_a_number() {
        assert_eq!(
            sorted(&["test10.ts", "test2.ts", "test.ts"]),
            ["test.ts", "test2.ts", "test10.ts"]
        );
        assert_eq!(
            sorted(&["ab", "a1", "a-b", "a", "a.b"]),
            ["a", "a-b", "a.b", "a1", "ab"]
        );
    }

    #[test]
    fn non_ascii_names_ignore_case_in_code_point_order() {
        assert_eq!(sorted(&["ört", "zeta", "Ört"]), ["zeta", "Ört", "ört"]);
    }
}
