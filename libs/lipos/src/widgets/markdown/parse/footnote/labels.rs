// SPDX-License-Identifier: MIT OR Apache-2.0
//! The footnote labels a document defines, and which of them count: all of
//! them up to [`MAX_FOOTNOTES`] distinct labels, past that the first
//! [`MAX_FOOTNOTES`] defined (in source order), so references and their
//! rebuilds stay bounded however many definitions hostile text holds.

extern crate alloc;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};

use crate::widgets::markdown::parse::MAX_FOOTNOTES;

/// The defined labels (normalized) and how many definitions each has.
#[derive(Default)]
pub(crate) struct Labels {
    counts: BTreeMap<String, u32>,
    /// Past `MAX_FOOTNOTES` distinct labels: the ones that count.
    honored: Option<BTreeSet<String>>,
    /// Walks over every definition, so far (tests count them).
    #[cfg(test)]
    pub scans: usize,
}

impl Labels {
    /// Whether references to `label` are references.
    pub fn contains(&self, label: &str) -> bool {
        match &self.honored {
            Some(honored) => honored.contains(label),
            None => self.counts.contains_key(label),
        }
    }

    /// Count the definitions of `added` and take away those of `removed`
    /// (counted before). `order` lists every definition's label in source
    /// order, asked for only past `MAX_FOOTNOTES` labels when the
    /// definitions changed. Returns the labels that started or stopped
    /// counting.
    pub fn recount<'a>(
        &mut self,
        added: impl Iterator<Item = &'a str>,
        removed: impl Iterator<Item = &'a str>,
        order: impl FnOnce() -> Vec<String>,
    ) -> Vec<String> {
        let (added, removed): (Vec<&str>, Vec<&str>) = (added.collect(), removed.collect());
        // The same labels in the same order where they were: the source
        // order of all definitions, so what counts, is as it was.
        if added == removed {
            return Vec::new();
        }
        // Adding first: a label both added and removed never touches zero.
        let mut crossed = BTreeSet::new();
        for label in added {
            let count = self.counts.entry(String::from(label)).or_insert(0);
            if *count == 0 {
                crossed.insert(String::from(label));
            }
            *count += 1;
        }
        for label in removed {
            if let Some(count) = self.counts.get_mut(label) {
                *count -= 1;
                if *count == 0 {
                    self.counts.remove(label);
                    crossed.insert(String::from(label));
                }
            }
        }
        let was = self.honored.take();
        if was.is_none() && self.counts.len() <= MAX_FOOTNOTES {
            return crossed.into_iter().collect();
        }
        if self.counts.len() > MAX_FOOTNOTES {
            #[cfg(test)]
            {
                self.scans += 1;
            }
            let mut honored = BTreeSet::new();
            for label in order() {
                if honored.len() == MAX_FOOTNOTES {
                    break;
                }
                honored.insert(label);
            }
            self.honored = Some(honored);
        }
        // Before, a label counted if honored, or (below the limit) if
        // defined: defined now unless it crossed zero, or the reverse.
        let counted = |label: &str| match &was {
            Some(honored) => honored.contains(label),
            None => self.counts.contains_key(label) != crossed.contains(label),
        };
        let mut candidates: BTreeSet<&str> = self.counts.keys().map(String::as_str).collect();
        candidates.extend(crossed.iter().map(String::as_str));
        candidates.extend(was.iter().flatten().map(String::as_str));
        candidates
            .into_iter()
            .filter(|label| counted(label) != self.contains(label))
            .map(String::from)
            .collect()
    }
}
