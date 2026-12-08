//! `*` / `?` patterns as in `ssh_config` and `known_hosts`.

/// Whether the whole `text` fits `pattern`. Upper and lower case are the same.
pub(crate) fn matches(pattern: &str, text: &str) -> bool {
    let fold = |s: &str| -> Vec<char> { s.chars().map(|c| c.to_ascii_lowercase()).collect() };
    let (pattern, text) = (fold(pattern), fold(text));
    let (mut p, mut t) = (0, 0);
    // Where to go on when the last `*` has to take one more character.
    let mut retry: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                retry = Some((p + 1, t));
                p += 1;
            }
            Some(c) if *c == '?' || *c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => match retry {
                Some((after_star, taken)) => {
                    retry = Some((after_star, taken + 1));
                    p = after_star;
                    t = taken + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// A pattern list: at least one pattern fits, and none that starts with `!`.
pub(crate) fn list_matches<'a>(patterns: impl Iterator<Item = &'a str>, text: &str) -> bool {
    let mut found = false;
    for pattern in patterns {
        match pattern.strip_prefix('!') {
            Some(negated) if matches(negated, text) => return false,
            Some(_) => {}
            None => found |= matches(pattern, text),
        }
    }
    found
}

pub(crate) fn is_wildcard(pattern: &str) -> bool {
    pattern.contains(['*', '?'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        assert!(matches("*.example.com", "WEB.example.com"));
        assert!(!matches("*.example.com", "example.com"));
        assert!(matches("10.0.?.*", "10.0.1.22"));
        assert!(matches("a*b*c", "axxbyybzc"));
        assert!(!matches("a*b", "abc"));
        assert!(matches("*", ""));
        assert!(!matches("?", ""));
    }

    #[test]
    fn lists_with_negation() {
        let list = || ["*.example.com", "!bad.example.com"].into_iter();
        assert!(list_matches(list(), "web.example.com"));
        assert!(!list_matches(list(), "bad.example.com"));
        assert!(!list_matches(["!other"].into_iter(), "web"));
    }
}
