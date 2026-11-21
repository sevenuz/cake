use crate::error;
use crate::item::{Item, Status};
use crate::store::{Store, MAX_DEPTH};
use crate::util;
use std::collections::HashSet;
use std::error::Error;

/// which items a command acts on
#[derive(Debug)]
pub struct Selector {
    pub ids: Vec<String>,
    pub children: Vec<String>,
    pub parents: Vec<String>,
    pub tags: Vec<String>,
    /// `-t rule/goal`: each group needs one of its tags
    pub any_tags: Vec<Vec<String>>,
    pub exclude_tags: Vec<String>,
    /// `--along ID`: the top level, every item from the top down to ID and
    /// the direct children of each; "" only the top level
    pub along: Option<String>,
    /// only these ids, e.g. from `--new-for` (the store's history)
    pub only: Option<HashSet<String>>,
    pub before: Option<i64>, // time in seconds relative to now
    pub after: Option<i64>,  // time in seconds relative to now
    pub started: bool,
    pub stopped: bool,
    pub rparents: bool,  // recursive for parents
    pub rchildren: bool, // recursive for children
    or: bool,            // use or concatenation of selectors
    pub search: Option<String>, // lowercase substring of the content
    pub status: Vec<Option<Status>>, // None selects notes
    pub ready: bool,
    pub blocked: bool,
    pub by: Option<String>,
    /// any of these assignees
    pub assignee: Vec<String>,
    pub childless: bool,
    /// free fields that must be set
    pub has: Vec<String>,
    /// free fields with this value (lists: containing it)
    pub where_: Vec<(String, String)>,
}

impl Selector {
    pub fn new(
        ids: &Option<String>,
        children: &Option<String>,
        parents: &Option<String>,
        tags: &Option<String>,
        before: &Option<String>,
        after: &Option<String>,
        started: &bool,
        stopped: &bool,
        recursive: &u8,
        or: &bool,
    ) -> Result<Selector, Box<dyn Error>> {
        let exclude_tags = util::split_comma_exclude_tags(tags.to_owned().unwrap_or("".to_string()));
        let (any_tags, tags): (Vec<String>, Vec<String>) =
            util::split_comma_tags(tags.to_owned().unwrap_or("".to_string())).into_iter().partition(|t| t.contains('/'));
        Ok(Selector {
            ids: util::split_comma_cleanup(ids.to_owned().unwrap_or("".to_string())),
            children: util::split_comma_cleanup(children.to_owned().unwrap_or("".to_string())),
            parents: util::split_comma_cleanup(parents.to_owned().unwrap_or("".to_string())),
            tags,
            any_tags: any_tags
                .iter()
                .map(|g| g.split('/').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect())
                .collect(),
            along: None,
            only: None,
            exclude_tags,
            before: util::parse_time(&before.to_owned().unwrap_or("".to_string()))?,
            after: util::parse_time(&after.to_owned().unwrap_or("".to_string()))?,
            started: *started,
            stopped: *stopped,
            rparents: *recursive > 1, // -rr only parents, -rrr both
            rchildren: *recursive == 1 || *recursive > 2, // -r only children, -rrr both
            or: *or,
            search: None,
            status: vec![],
            ready: false,
            blocked: false,
            by: None,
            assignee: vec![],
            childless: false,
            has: vec![],
            where_: vec![],
        })
    }

    /// sets the filters that are not part of `new`
    pub fn with_filters(
        mut self,
        search: &Option<String>,
        status: &Option<String>,
        ready: bool,
        blocked: bool,
        by: &Option<String>,
    ) -> Result<Selector, Box<dyn Error>> {
        self.search = search.as_ref().map(|s| s.to_lowercase());
        self.status = util::split_comma_cleanup(status.to_owned().unwrap_or_default())
            .iter()
            .map(|s| Status::parse(s))
            .collect::<Result<_, _>>()
            .map_err(error::invalid)?;
        self.ready = ready;
        self.blocked = blocked;
        self.by = by.to_owned();
        Ok(self)
    }

    /// check if selector is empty, except exclude_tags
    pub fn is_empty(&self) -> bool {
        self.criteria(None).is_empty()
    }

    /// the criteria that are set; exclude_tags are no criterion, `keeps`
    /// applies them
    fn criteria(&self, store: Option<&Store>) -> Vec<Criterion<'_>> {
        use Criterion::*;
        let list = |l: &[String]| !l.is_empty();
        [
            list(&self.ids).then_some(Ids(&self.ids)),
            list(&self.children).then_some(Children(&self.children)),
            list(&self.parents).then_some(Parents(&self.parents)),
            list(&self.tags).then_some(Tags(&self.tags)),
            (!self.any_tags.is_empty()).then_some(AnyTags(&self.any_tags)),
            self.along.as_deref().map(|id| Along(store.map(|s| along(s, id)).unwrap_or_default())),
            self.only.as_ref().map(Only),
            self.before.map(Before),
            self.after.map(After),
            self.started.then_some(Started),
            self.stopped.then_some(Stopped),
            self.search.as_deref().map(Search),
            (!self.status.is_empty()).then_some(Status(&self.status)),
            self.ready.then_some(Ready),
            self.blocked.then_some(Blocked),
            self.by.as_deref().map(By),
            list(&self.assignee).then_some(Assignee(&self.assignee)),
            self.childless.then_some(Childless),
            list(&self.has).then_some(Has(&self.has)),
            (!self.where_.is_empty()).then_some(Where(&self.where_)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// false for an item with an excluded tag
    pub fn keeps(&self, key: &str, store: &Store) -> bool {
        store.get_item(key).is_some_and(|i| !util::contains_element(i.tags(), &self.exclude_tags))
    }

    /// the set parts, one line (for `-d`)
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = vec![];
        let mut list = |name: &str, v: &[String]| {
            if !v.is_empty() {
                parts.push(format!("{}={}", name, v.join(",")));
            }
        };
        list("ids", &self.ids);
        list("children", &self.children);
        list("parents", &self.parents);
        list("tags", &self.tags);
        let any: Vec<String> = self.any_tags.iter().map(|g| g.join("/")).collect();
        list("any-tags", &any);
        let along: Vec<String> = self.along.iter().map(|a| if a.is_empty() { "(top level)".into() } else { a.clone() }).collect();
        list("along", &along);
        let mut only: Vec<String> = self.only.iter().flatten().cloned().collect();
        only.sort();
        if self.only.as_ref().is_some_and(|o| o.is_empty()) {
            only.push("(nothing)".into());
        }
        list("new-for", &only);
        list("not-tags", &self.exclude_tags);
        list("assignee", &self.assignee);
        list("has", &self.has);
        let wh: Vec<String> = self.where_.iter().map(|(k, v)| format!("{}={}", k, v)).collect();
        list("where", &wh);
        let st: Vec<String> = self.status.iter().map(|s| s.as_ref().map_or("note".to_string(), |s| format!("{:?}", s).to_lowercase())).collect();
        list("status", &st);
        if let Some(s) = &self.search {
            parts.push(format!("search={}", s));
        }
        if let Some(b) = &self.by {
            parts.push(format!("by={}", b));
        }
        for (on, name) in [(self.ready, "ready"), (self.blocked, "blocked"), (self.childless, "childless"), (self.started, "started"), (self.stopped, "stopped"), (self.or, "or")] {
            if on {
                parts.push(name.to_string());
            }
        }
        if parts.is_empty() { "everything".into() } else { parts.join(" ") }
    }

    pub fn get(&self, store: &Store, recursive: bool) -> Vec<String> {
        crate::out::debug(&format!("selector: {}", self.describe()));
        let criteria = self.criteria(Some(store));
        // or: any criterion (all items without one), else all of them
        let mut r: Vec<String> = store
            .get()
            .iter()
            .filter(|(id, item)| match self.or {
                true => criteria.is_empty() || criteria.iter().any(|c| c.matches(id, item, store, false)),
                false => criteria.iter().all(|c| c.matches(id, item, store, true)),
            })
            .map(|(id, _)| id.clone())
            .collect();
        if recursive {
            let up = r.iter().filter(|_| self.rparents).flat_map(|id| store.ancestors(id).take(MAX_DEPTH - 1));
            let down = r.iter().filter(|_| self.rchildren).flat_map(|id| store.descendants(id));
            let more: Vec<String> = up.chain(down).map(|i| i.id().clone()).collect();
            for i in more {
                if !r.contains(&i) {
                    r.push(i);
                }
            }
        }
        r.retain(|key| self.keeps(key, store));
        r
    }
}

/// one set criterion of a selector
enum Criterion<'a> {
    Ids(&'a [String]),
    Children(&'a [String]),
    Parents(&'a [String]),
    Tags(&'a [String]),
    /// `-t a/b`: every group needs one of its tags (or: any group)
    AnyTags(&'a [Vec<String>]),
    /// `--along`: the precomputed set
    Along(HashSet<String>),
    /// `--new-for`: ids from the store's history
    Only(&'a HashSet<String>),
    Before(i64),
    After(i64),
    Started,
    Stopped,
    /// lowercase
    Search(&'a str),
    Status(&'a [Option<Status>]),
    Ready,
    Blocked,
    By(&'a str),
    Assignee(&'a [String]),
    Childless,
    Has(&'a [String]),
    Where(&'a [(String, String)]),
}

impl Criterion<'_> {
    /// `all`: a list criterion needs every listed value (and), else one (or)
    fn matches(&self, id: &str, item: &Item, store: &Store, all: bool) -> bool {
        fn listed<T>(want: &[T], all: bool, has: impl Fn(&T) -> bool) -> bool {
            if all { want.iter().all(has) } else { want.iter().any(has) }
        }
        let among = |want: &[String], have: &[String]| {
            if all { util::is_subset(want, have) } else { util::contains_element(have, want) }
        };
        match self {
            Criterion::Ids(ids) => ids.iter().any(|i| i == id),
            Criterion::Children(c) => among(c, item.children()),
            Criterion::Parents(p) => listed(p, all, |p| item.parent() == Some(p.as_str())),
            Criterion::Tags(t) => among(t, item.tags()),
            Criterion::AnyTags(g) => listed(g, all, |g| g.iter().any(|t| item.tags().contains(t))),
            Criterion::Along(set) => set.contains(id),
            Criterion::Only(set) => set.contains(id),
            Criterion::Before(t) => item.timestamp() < *t,
            Criterion::After(t) => item.timestamp() > *t,
            Criterion::Started => item.is_started(),
            Criterion::Stopped => !item.is_started(),
            Criterion::Search(s) => item.content().to_lowercase().contains(s),
            Criterion::Status(s) => s.contains(&item.status()),
            Criterion::Ready => store.is_ready(id),
            Criterion::Blocked => store.is_blocked(id),
            Criterion::By(by) => item.by().is_some_and(|b| b == by),
            Criterion::Assignee(a) => item.assignee().is_some_and(|x| a.contains(x)),
            Criterion::Childless => item.children().is_empty(),
            Criterion::Has(keys) => listed(keys, all, |k| item.field(k).is_some()),
            Criterion::Where(w) => listed(w, all, |(k, v)| field_is(item, k, v)),
        }
    }
}

/// `--along`: the top level, the path from the top down to `id` and the
/// direct children of every item on it
fn along(store: &Store, id: &str) -> HashSet<String> {
    let mut set: HashSet<String> = store.get().values().filter(|i| i.parent().is_none()).map(|i| i.id().clone()).collect();
    for step in store.get_item(id).into_iter().chain(store.ancestors(id)) {
        set.insert(step.id().clone());
        set.extend(step.children().iter().cloned());
    }
    set
}

/// the free field `key` is `value` (compared as text), or a list holding it
fn field_is(item: &Item, key: &str, value: &str) -> bool {
    use serde_yaml_ng::Value;
    let text = |v: &Value| crate::fields::text(v).unwrap_or_default();
    match item.field(key) {
        Some(Value::Sequence(l)) => l.iter().any(|x| text(x) == value),
        Some(v) => text(v) == value,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with(items: Vec<Item>) -> Store {
        let mut store =
            Store::new(std::path::Path::new("/definitely/does/not/exist/cake-selector-test")).unwrap();
        for item in items {
            store.add(item);
        }
        store
    }

    fn tagged(id: &str, tags: &[&str]) -> Item {
        let mut item = Item::new(id.to_string(), vec![], None, vec![]);
        item.append_tags(tags.iter().map(|t| t.to_string()).collect());
        item
    }

    fn selector(tags: &str, or: bool) -> Selector {
        Selector::new(
            &None,
            &None,
            &None,
            &Some(tags.to_string()),
            &None,
            &None,
            &false,
            &false,
            &0,
            &or,
        )
        .unwrap()
    }

    #[test]
    fn and_selector_requires_every_tag_to_match() {
        let store = store_with(vec![
            tagged("a", &["work", "urgent"]),
            tagged("b", &["work"]),
            tagged("c", &["urgent"]),
        ]);
        let mut result = selector("work,urgent", false).get(&store, false);
        result.sort();
        assert_eq!(result, vec!["a".to_string()]);
    }

    #[test]
    fn or_selector_matches_any_tag() {
        let store = store_with(vec![
            tagged("a", &["work"]),
            tagged("b", &["urgent"]),
            tagged("c", &["idle"]),
        ]);
        let mut result = selector("work,urgent", true).get(&store, false);
        result.sort();
        assert_eq!(result, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn exclude_tag_removes_matching_items() {
        let store = store_with(vec![
            tagged("a", &["work"]),
            tagged("b", &["work", "blocked"]),
        ]);
        let result = selector("work,~blocked", false).get(&store, false);
        assert_eq!(result, vec!["a".to_string()]);
    }

    fn filtered(search: Option<&str>, status: Option<&str>, ready: bool, blocked: bool) -> Selector {
        let none = Selector::new(&None, &None, &None, &None, &None, &None, &false, &false, &0, &false);
        none.unwrap()
            .with_filters(
                &search.map(String::from),
                &status.map(String::from),
                ready,
                blocked,
                &None,
            )
            .unwrap()
    }

    fn sorted(mut v: Vec<String>) -> Vec<String> {
        v.sort();
        v
    }

    fn task(id: &str, status: Status) -> Item {
        let mut item = Item::new(id.into(), vec![], None, vec![]);
        item.set_status(status);
        item
    }

    #[test]
    fn search_and_status_filters() {
        let mut note = Item::new("n".into(), vec![], None, vec![]);
        note.set_content("# Meeting NOTES".into());
        let store = store_with(vec![note, task("d", Status::Done), task("t", Status::Task)]);

        assert_eq!(filtered(Some("meeting notes"), None, false, false).get(&store, false), vec!["n"]);
        assert_eq!(filtered(None, Some("none"), false, false).get(&store, false), vec!["n"]);
        assert_eq!(sorted(filtered(None, Some("todo,done"), false, false).get(&store, false)), vec!["d", "t"]);
        assert!(Selector::new(&None, &None, &None, &None, &None, &None, &false, &false, &0, &false)
            .unwrap()
            .with_filters(&None, &Some("closed".into()), false, false, &None)
            .is_err());
    }

    #[test]
    fn ready_and_blocked_follow_open_blockers() {
        let mut blocked = task("a", Status::Task);
        blocked.set_blocked_by(vec!["b".into()]);
        let mut unblocked = task("c", Status::Task);
        unblocked.set_blocked_by(vec!["d".into()]);
        let store = store_with(vec![
            blocked,
            task("b", Status::Doing),
            unblocked,
            task("d", Status::Done),
            tagged("note", &[]),
        ]);

        assert_eq!(filtered(None, None, false, true).get(&store, false), vec!["a"]);
        assert_eq!(sorted(filtered(None, None, true, false).get(&store, false)), vec!["b", "c"]);
    }

    #[test]
    fn childless_selects_items_without_children() {
        let mut store = store_with(vec![tagged("p", &[]), tagged("q", &[])]);
        store.add(Item::new("c".into(), vec![], Some("p".into()), vec![]));
        let mut s = filtered(None, None, false, false);
        s.childless = true;
        assert_eq!(sorted(s.get(&store, false)), vec!["c", "q"]);
    }

    #[test]
    fn recursive_adds_ancestors_and_descendants() {
        let mut store = store_with(vec![tagged("a", &[]), tagged("x", &[])]);
        store.add(Item::new("b".into(), vec![], Some("a".into()), vec![]));
        store.add(Item::new("c".into(), vec![], Some("b".into()), vec![]));
        let get = |r: u8| {
            let s = Selector::new(&Some("b".into()), &None, &None, &None, &None, &None, &false, &false, &r, &false);
            sorted(s.unwrap().get(&store, true))
        };
        assert_eq!(get(0), vec!["b"]);
        assert_eq!(get(1), vec!["b", "c"], "-r: children");
        assert_eq!(get(2), vec!["a", "b"], "-rr: parents");
        assert_eq!(get(3), vec!["a", "b", "c"], "-rrr: both");
    }

    #[test]
    fn has_needs_every_field_with_and_one_with_or() {
        let mut a = tagged("a", &[]);
        a.set_field("x", 1.into()).unwrap();
        a.set_field("y", 1.into()).unwrap();
        let mut b = tagged("b", &[]);
        b.set_field("x", 1.into()).unwrap();
        let store = store_with(vec![a, b, tagged("c", &[])]);
        let has = |or: bool| {
            let mut s = Selector::new(&None, &None, &None, &None, &None, &None, &false, &false, &0, &or).unwrap();
            s.has = vec!["x".into(), "y".into()];
            sorted(s.get(&store, false))
        };
        assert_eq!(has(false), vec!["a"]);
        assert_eq!(has(true), vec!["a", "b"]);
        let none = Selector::new(&None, &None, &None, &None, &None, &None, &false, &false, &0, &true).unwrap();
        assert_eq!(sorted(none.get(&store, false)), vec!["a", "b", "c"], "or without criteria: all");
    }

    #[test]
    fn is_empty_true_only_without_any_selector_criteria() {
        let none = Selector::new(
            &None, &None, &None, &None, &None, &None, &false, &false, &0, &false,
        )
        .unwrap();
        assert!(none.is_empty());

        assert!(!selector("x", false).is_empty());
    }
}
