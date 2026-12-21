//! fuzzy find over the items of a store (the dashboard's `/`): every word
//! of the query matches the title or the id fuzzily (fzf's scoring, the
//! crate nucleo-matcher), else the body as a plain word

use crate::item::Item;
use crate::store::Store;
use nucleo_matcher::pattern::{Atom, AtomKind, CaseMatching, Normalization};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// an item that matches every word of a query
#[derive(Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    /// words found only in the body: they rank lower
    pub body_only: usize,
    /// fzf's score, summed over the words found in the title or id
    pub score: u32,
    /// chars of the title that matched, for highlighting
    pub title_chars: Vec<usize>,
}

/// what a find looks at: open tasks, inbox and review items, notes; not
/// done or dropped ones
fn findable(i: &Item) -> bool {
    i.status().is_none_or(|s| s.is_open())
}

/// the items of `store` matching every word of `query`, best first: fewer
/// body-only words, then the higher score, then the shorter title. Empty
/// for an empty query
pub fn find(store: &Store, query: &str) -> Vec<Hit> {
    let atoms: Vec<(Atom, String)> = query
        .split_whitespace()
        .map(|w| (Atom::new(w, CaseMatching::Smart, Normalization::Smart, AtomKind::Fuzzy, false), w.to_string()))
        .collect();
    if atoms.is_empty() {
        return vec![];
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut hits: Vec<(Hit, usize)> = store
        .get()
        .values()
        .filter(|i| findable(i))
        .filter_map(|i| hit(i, &atoms, &mut matcher).map(|h| (h, i.title().chars().count())))
        .collect();
    hits.sort_by(|(a, la), (b, lb)| a.body_only.cmp(&b.body_only).then(b.score.cmp(&a.score)).then(la.cmp(lb)).then(a.id.cmp(&b.id)));
    hits.into_iter().map(|(h, _)| h).collect()
}

/// `i` when every word matches: the best of title and id, else the body
fn hit(i: &Item, atoms: &[(Atom, String)], matcher: &mut Matcher) -> Option<Hit> {
    let title = i.title();
    let body = i.content();
    let lower = body.to_lowercase();
    let (mut tbuf, mut ibuf) = (vec![], vec![]);
    let mut out = Hit { id: i.id().clone(), body_only: 0, score: 0, title_chars: vec![] };
    for (atom, word) in atoms {
        let mut at = vec![];
        let in_title = atom.indices(Utf32Str::new(&title, &mut tbuf), matcher, &mut at);
        let in_id = atom.score(Utf32Str::new(i.id(), &mut ibuf), matcher);
        match (in_title, in_id) {
            // smart case as in the title: a capital makes it exact
            (None, None) if in_body(body, &lower, word) => out.body_only += 1,
            (None, None) => return None,
            (t, d) => {
                out.score += u32::from(t.unwrap_or(0).max(d.unwrap_or(0)));
                // highlighted only where the title is the better match
                if t >= d {
                    out.title_chars.extend(at.iter().map(|&c| c as usize));
                }
            }
        }
    }
    out.title_chars.sort_unstable();
    out.title_chars.dedup();
    Some(out)
}

fn in_body(body: &str, lower: &str, word: &str) -> bool {
    if word.chars().any(char::is_uppercase) {
        body.contains(word)
    } else {
        lower.contains(word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(items: &[(&str, &str)]) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("items");
        std::fs::create_dir_all(&path).unwrap();
        for (id, text) in items {
            std::fs::write(path.join(format!("{}.md", id)), format!("---\nid: {}\nstatus: task\n---\n{}\n", id, text)).unwrap();
        }
        let s = Store::new(dir.path()).unwrap();
        (dir, s)
    }

    fn ids(store: &Store, q: &str) -> Vec<String> {
        find(store, q).into_iter().map(|h| h.id).collect()
    }

    #[test]
    fn letters_in_order_find_the_item_best_first() {
        let (_d, s) = store(&[
            ("error-hints", "# Error messages say what to do"),
            ("tui-filter", "# Filter and search in dashboard and form"),
            ("edit-rename", "# Edit in the editor: id change renames"),
        ]);
        assert_eq!(ids(&s, "errhint"), ["error-hints"], "title and id are matched apart");
        let (_d2, t) = store(&[("a", "# Every dish is tasty"), ("b", "# Edit the list")]);
        assert_eq!(ids(&t, "edit"), ["b", "a"], "a run of letters beats scattered ones");
        assert_eq!(ids(&s, "editor renames"), ["edit-rename"], "every word must match");
        assert!(ids(&s, "").is_empty() && ids(&s, "  ").is_empty());
        assert!(ids(&s, "zzz").is_empty());
    }

    #[test]
    fn a_word_only_in_the_body_ranks_below_the_title() {
        let (_d, s) = store(&[("a", "# Venue list\n\nthe paper goes here"), ("b", "# Paper draft")]);
        assert_eq!(ids(&s, "paper"), ["b", "a"]);
        let a = find(&s, "paper").into_iter().find(|h| h.id == "a").unwrap();
        assert_eq!((a.body_only, a.title_chars.len()), (1, 0));
    }

    #[test]
    fn accents_and_case_and_highlights() {
        let (_d, s) = store(&[("ueber", "# Über die Arbeit"), ("huber", "# Huber")]);
        assert_eq!(ids(&s, "uber"), ["ueber", "huber"], "ü matches u, a word start ranks higher");
        assert_eq!(ids(&s, "Uber"), ["ueber"], "a capital makes the word case sensitive");
        let h = &find(&s, "arb")[0];
        assert_eq!(h.title_chars, [9, 10, 11], "chars of the title, counted in chars");
    }

    #[test]
    fn closed_items_are_not_found_notes_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("items");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("n.md"), "---\nid: n\n---\n# Paper note\n").unwrap();
        std::fs::write(path.join("d.md"), "---\nid: d\nstatus: done\nclosed: 2026-12-01T10:00:00+01:00\n---\n# Paper done\n").unwrap();
        let s = Store::new(dir.path()).unwrap();
        assert_eq!(ids(&s, "paper"), ["n"]);
    }
}
