//! Adapted from NEE f1b786ca crates/core/src/memory/{search,learning/mod}.rs
//! (Apache-2.0). Match complete phrases and abstain on conflicting feedback.
use crate::{Error, Result, hermes, require};
use std::collections::BTreeSet;
fn terms(s: &str) -> Result<Vec<String>> {
    hermes::safe(s)?;
    let words: Vec<_> = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        // Unicode lowercase expands Turkish dotted capital I into two code
        // points. Keep the same single letter as a reviewed lowercase trigger.
        .map(|t| t.to_lowercase().replace("i\u{307}", "i"))
        .collect();
    require(
        (1..=32).contains(&words.len()) && words.iter().all(|t| t.len() <= 64),
        Error::Limit,
    )?;
    Ok(words)
}

fn contains(phrase: &str, words: &[String]) -> bool {
    let len = phrase.split(' ').count();
    words
        .windows(len)
        .any(|part| part.iter().map(String::as_str).eq(phrase.split(' ')))
}

pub(super) fn negated(words: &[String]) -> bool {
    words.iter().any(|w| {
        matches!(
            w.as_str(),
            "no" | "not"
                | "without"
                | "never"
                | "skip"
                | "except"
                | "avoid"
                | "ignore"
                | "disable"
                | "hariç"
                | "yapma"
                | "olmadan"
                | "atla"
                | "istemiyorum"
                | "değil"
                | "degil"
                | "kullanma"
                | "uygulama"
                | "istemem"
                | "haric"
                | "olmasın"
                | "dont"
                | "exclude"
                | "forbid"
                | "disabled"
        )
    })
}
pub(super) fn consensus<K: Ord, T: Eq + Copy>(rows: impl Iterator<Item = (K, T)>) -> Option<T> {
    let mut areas = BTreeSet::new();
    let mut label = None;
    for (area, y) in rows {
        if label.is_some_and(|prior| prior != y) {
            return None;
        }
        label = Some(y);
        areas.insert(area);
    }
    label.filter(|_| areas.len() >= 2)
}

pub(super) fn matches(text: &str, trigger: &str) -> Result<bool> {
    let words = terms(text)?;
    let contraction = words.windows(2).any(|w| w == ["don", "t"]);
    Ok(!negated(&words) && !contraction && contains(trigger, &words))
}
