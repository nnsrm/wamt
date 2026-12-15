//! "Did I mean the same project twice?" — Levenshtein distance, written by
//! hand so there is no mystery dependency.
//!
//! The distance is the minimum number of single-character edits (insert,
//! delete, replace) that turn `a` into `b`. "development" vs "developmnt" = 1.
//!
//! The table is built row by row: `prev[j]` is the distance between the first
//! i characters of a and the first j characters of b. We keep only two rows
//! because each row only depends on the one above it.

pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();

    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr: Vec<usize> = vec![0; b.len() + 1];

    for i in 1..=a.len() {
        curr[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1) // delete from a
                .min(curr[j - 1] + 1) // insert into a
                .min(prev[j - 1] + cost); // replace
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

/// All pairs closer than `max`, without repeating (a,b) as (b,a).
pub fn similar_pairs(words: &[String], max: usize) -> Vec<(String, String, usize)> {
    let mut found = Vec::new();
    for (i, a) in words.iter().enumerate() {
        for b in words.iter().skip(i + 1) {
            let d = distance(a, b);
            if d <= max && d > 0 {
                found.push((a.clone(), b.clone(), d));
            }
        }
    }
    found.sort_by_key(|(a, b, d)| (*d, a.clone(), b.clone()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_distances() {
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("development", "developmnt"), 1);
        assert_eq!(distance("MMSNET001", "MMSNET001"), 0);
        assert_eq!(distance("TSSTEN006", "TSSTEN007"), 1);
        assert_eq!(distance("", "abc"), 3);
    }

    #[test]
    fn pairs_are_not_repeated() {
        let words: Vec<String> = ["dev", "dve", "review"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let pairs = similar_pairs(&words, 2);
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].2, 2);
    }
}
