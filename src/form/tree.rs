//! the tree every module shows: the items a module works on (matches),
//! their parents up to `depth` levels as context, items changed this run
//! (kept until quit), and what the user opened (body and hidden children).

use super::*;
use crate::item::Item;
use crate::tui::fields::status_of;
use std::collections::{HashMap, HashSet};

pub(super) struct Tree<'a> {
    all: &'a [&'a Item],
    by_id: HashMap<&'a str, &'a Item>,
    /// the module's items, editable
    pub matched: HashSet<String>,
    /// changed this run: shown with a check and editable, even when they no
    /// longer match
    pub changed: HashSet<String>,
    /// open rows: every child shown
    pub opened: HashSet<String>,
    /// parents shown above a match (config tree_depth)
    pub depth: usize,
    /// the mark (None: the status mark) and color of open module items
    pub accent: Option<(Option<&'static str>, Color)>,
    /// items by this author in the theme's `mine` color (ALL)
    pub mine: Option<String>,
    /// tags dim after the title
    pub tags: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub id: String,
    /// tree lines before the title
    pub prefix: String,
    /// a match or changed; the rest is context
    pub editable: bool,
    /// context shown because its parent is open (not a parent itself)
    pub revealed: bool,
    /// ancestors above this row are not shown
    pub cut_above: bool,
    /// children not shown
    pub hidden: usize,
    pub changed: bool,
    pub opened: bool,
}

impl<'a> Tree<'a> {
    pub fn new(all: &'a [&'a Item], matched: impl IntoIterator<Item = String>, depth: usize) -> Self {
        let by_id = all.iter().map(|i| (i.id().as_str(), *i)).collect();
        Tree { all, by_id, matched: matched.into_iter().collect(), changed: HashSet::new(), opened: HashSet::new(), depth, accent: None, mine: None, tags: false }
    }

    pub fn item(&self, id: &str) -> Option<&'a Item> {
        self.by_id.get(id).copied()
    }

    /// rows in tree order (the order of `all`, children under their parent)
    pub fn rows(&self) -> Vec<Row> {
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for i in self.all {
            children.entry(parent_of(i)).or_default().push(i.id().as_str());
        }
        let exists = |id: &str| !id.is_empty() && self.item(id).is_some();
        let visible: HashSet<&str> = self.matched.iter().chain(&self.changed).map(String::as_str).filter(|id| exists(id)).collect();
        let mut shown: HashSet<&str> = HashSet::new();
        // parents (dim), the rest of shown are matches or revealed children
        let mut parents: HashSet<&str> = HashSet::new();
        for v in &visible {
            shown.insert(v);
            let mut cur = parent_of(self.item(v).unwrap());
            for _ in 0..self.depth {
                if !exists(cur) {
                    break;
                }
                shown.insert(cur);
                parents.insert(cur);
                cur = parent_of(self.item(cur).unwrap());
            }
        }
        // opened rows show all children, one more parent and that parent's
        // other children (the row's siblings); a shown row may be open as well
        loop {
            let mut more: Vec<&str> = vec![];
            for id in shown.iter().filter(|id| self.opened.contains(**id)) {
                more.extend(children.get(*id).into_iter().flatten().copied().filter(|c| !shown.contains(c)));
                let up = parent_of(self.item(id).unwrap());
                if exists(up) {
                    if !shown.contains(up) {
                        more.push(up);
                        parents.insert(up);
                    }
                    more.extend(children.get(up).into_iter().flatten().copied().filter(|c| !shown.contains(c)));
                }
            }
            if more.is_empty() {
                break;
            }
            shown.extend(more);
        }
        let mut out = vec![];
        let roots: Vec<&str> = self.all.iter().map(|i| i.id().as_str()).filter(|id| shown.contains(id) && !shown.contains(parent_of(self.item(id).unwrap()))).collect();
        for r in roots {
            self.walk(r, ("", ""), &children, &shown, &(&visible, &parents), &mut out);
        }
        out
    }

    fn walk(&self, id: &str, prefix: (&str, &str), children: &HashMap<&str, Vec<&str>>, shown: &HashSet<&str>, kinds: &(&HashSet<&str>, &HashSet<&str>), out: &mut Vec<Row>) {
        let (visible, parents) = *kinds;
        let g = style::g();
        let all_kids = children.get(id).map(Vec::as_slice).unwrap_or(&[]);
        let kids: Vec<&str> = all_kids.iter().copied().filter(|c| shown.contains(c)).collect();
        out.push(Row {
            id: id.to_string(),
            prefix: prefix.0.to_string(),
            editable: visible.contains(id),
            revealed: !visible.contains(id) && !parents.contains(id),
            cut_above: prefix.0.is_empty() && self.item(parent_of(self.item(id).unwrap())).is_some(),
            hidden: all_kids.len() - kids.len(),
            changed: self.changed.contains(id),
            opened: self.opened.contains(id),
        });
        for (n, c) in kids.iter().enumerate() {
            let last = n + 1 == kids.len();
            let own = format!("{}{}", prefix.1, if last { g.last } else { g.branch });
            let below = format!("{}{}", prefix.1, if last { g.space } else { g.pipe });
            self.walk(c, (&own, &below), children, shown, kinds, out);
        }
    }

    /// the lines of `rows` at `width`, the cursor on row `cur` (`dim_cursor`
    /// while the focus is elsewhere); `fields` gives what follows the title
    /// (true: a context row); the title is cut so both fit; one line per row
    pub fn lines(&self, rows: &[Row], cur: usize, width: u16, fields: &dyn Fn(&Item, bool) -> Vec<Span<'static>>, dim_cursor: bool) -> Vec<Line<'static>> {
        let (t, g) = (theme::t(), style::g());
        let w = width as usize;
        let mut out = vec![];
        for (n, r) in rows.iter().enumerate() {
            let Some(item) = self.item(&r.id) else { continue };
            let here = n == cur;
            let open = r.editable && !r.changed;
            let mut title = String::new();
            if r.changed {
                title.push_str(&format!("{} ", g.check));
            }
            if r.cut_above {
                title.push_str(&format!("{} {} ", g.ellipsis, g.select));
            }
            if let (true, Some((mark, _))) = (open, self.accent) {
                title.push_str(mark.unwrap_or_else(|| status_glyph(item)));
                title.push(' ');
            }
            title.push_str(&item.title());
            if r.hidden > 0 && !r.opened {
                title.push_str(&format!(" +{}", r.hidden));
            }
            let lead = format!("{} {}", if here { g.select } else { " " }, r.prefix);
            let after = fields(item, !r.editable);
            let after_w: usize = after.iter().map(Span::width).sum();
            let room = w.saturating_sub(lead.chars().count() + if after_w > 0 { after_w + 2 } else { 0 }).max(12);
            // tags go first when the row is too narrow
            let tags: String = if self.tags {
                item.tags().iter().map(|t| format!(" #{}", t)).collect()
            } else {
                String::new()
            };
            let tags = if title.chars().count() + tags.chars().count() <= room { tags } else { String::new() };
            let room = room - tags.chars().count();
            let title = crate::tui::cut(&title, room);
            // module items in the module's color, done ones green, parents
            // dim, revealed children dim and slanted
            let base = if open {
                self.accent.map_or(Style::default(), |(_, c)| Style::default().fg(c))
            } else if r.editable {
                Style::default().fg(t.ok)
            } else if r.revealed {
                dim().add_modifier(Modifier::ITALIC)
            } else {
                dim()
            };
            // the user's own items stand out from the agents' (context dimmer)
            let own = self.mine.as_deref().is_some_and(|u| item.by().is_some_and(|b| b == u));
            let base = match (own, open, r.editable) {
                (true, true, _) => base.fg(t.mine),
                (true, false, false) => base.fg(t.mine).add_modifier(Modifier::DIM),
                _ => base,
            };
            let style = match (here, dim_cursor) {
                (true, false) => base.add_modifier(Modifier::BOLD | Modifier::REVERSED),
                (true, true) => base.add_modifier(Modifier::BOLD),
                _ => base,
            };
            let mut spans = vec![Span::styled(lead, if here && !dim_cursor { focus_style() } else { dim() }), Span::styled(title, style)];
            if !tags.is_empty() {
                spans.push(Span::styled(tags, Style::default().fg(t.tag)));
            }
            if after_w > 0 {
                spans.push(Span::raw("  "));
                spans.extend(after);
            }
            out.push(Line::from(spans));
        }
        out
    }
}

/// the parent's id, "" at the top level
fn parent_of(i: &Item) -> &str {
    i.parent().unwrap_or("")
}

/// the status mark of an item (inbox ◇, task ○, begun ◐, review ◈, …)
pub(super) fn status_glyph(i: &Item) -> &'static str {
    let g = style::g();
    match status_of(i) {
        "inbox" => g.inbox,
        "task" if i.is_started() => g.running,
        "task" if i.is_paused() => g.doing,
        "task" => g.todo,
        "review" => g.review,
        "done" => g.done,
        "dropped" => g.dropped,
        _ => g.note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, parent: &str) -> Item {
        let mut i = Item::new(id.into(), vec![], (!parent.is_empty()).then(|| parent.to_string()), vec![]);
        i.set_content(format!("# title {}\n\nbody of {}", id, id));
        i
    }

    /// a > b > c > {d, e}; f top level
    fn items() -> Vec<Item> {
        vec![item("a", ""), item("b", "a"), item("c", "b"), item("d", "c"), item("e", "c"), item("f", "")]
    }

    /// the items for a tree, which borrows them
    fn leak(v: Vec<Item>) -> Vec<&'static Item> {
        v.into_iter().map(|i| &*Box::leak(Box::new(i))).collect()
    }

    fn all() -> Vec<&'static Item> {
        leak(items())
    }

    fn ids(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.id.as_str()).collect()
    }

    #[test]
    fn parents_up_to_depth_and_a_cut_above() {
        let all = all();
        let tree = Tree::new(&all, ["d".to_string()], 2);
        let rows = tree.rows();
        assert_eq!(ids(&rows), ["b", "c", "d"]);
        assert!(rows[0].cut_above, "a is not shown");
        assert!(!rows[1].cut_above && !rows[2].cut_above);
        assert_eq!(rows.iter().map(|r| r.editable).collect::<Vec<_>>(), [false, false, true]);
        let tree = Tree::new(&all, ["d".to_string()], 0);
        assert_eq!(ids(&tree.rows()), ["d"]);
        assert!(tree.rows()[0].cut_above);
        let tree = Tree::new(&all, ["d".to_string(), "f".to_string()], 9);
        let rows = tree.rows();
        assert_eq!(ids(&rows), ["a", "b", "c", "d", "f"]);
        assert!(!rows[0].cut_above && !rows[4].cut_above);
    }

    #[test]
    fn hidden_children_counted_and_open_reveals_them() {
        let all = all();
        let mut tree = Tree::new(&all, ["d".to_string()], 1);
        let rows = tree.rows();
        assert_eq!(ids(&rows), ["c", "d"]);
        assert_eq!(rows[0].hidden, 1, "e is not shown");
        tree.opened.insert("c".into());
        let rows = tree.rows();
        assert_eq!(ids(&rows), ["b", "c", "d", "e"], "children and one more parent");
        assert!(rows[0].cut_above && !rows[0].revealed, "b is a parent, a is still cut");
        assert_eq!(rows[1].hidden, 0);
        assert!(!rows[3].editable && rows[3].revealed, "a revealed sibling is context, marked");
        assert!(!rows[1].revealed, "c is a parent");
        // opening a revealed row reveals its children too
        let mut tree = Tree::new(&all, ["c".to_string()], 0);
        tree.opened.extend(["c".to_string(), "d".to_string()]);
        assert_eq!(ids(&tree.rows()), ["b", "c", "d", "e"]);
    }

    #[test]
    fn open_shows_the_parent_and_the_siblings_with_their_hidden_counts() {
        let mut all = items();
        all.push(item("g", "e"));
        let all = leak(all);
        let mut tree = Tree::new(&all, ["d".to_string()], 0);
        assert_eq!(ids(&tree.rows()), ["d"]);
        tree.opened.insert("d".into());
        let rows = tree.rows();
        assert_eq!(ids(&rows), ["c", "d", "e"], "parent and sibling");
        assert!(rows[2].revealed && rows[2].hidden == 1, "e hides g: +1");
        assert!(rows[0].cut_above && rows[0].hidden == 0);
        tree.opened.clear();
        assert_eq!(ids(&tree.rows()), ["d"], "o again closes");
    }

    #[test]
    fn changed_items_stay_and_unknown_ids_are_skipped() {
        let all = all();
        let mut tree = Tree::new(&all, ["gone".to_string()], 2);
        assert!(tree.rows().is_empty());
        tree.changed.insert("f".into());
        let rows = tree.rows();
        assert_eq!(ids(&rows), ["f"]);
        assert!(rows[0].changed && rows[0].editable);
    }

    #[test]
    fn lines_show_marks() {
        style::init("unicode");
        let all = all();
        let mut tree = Tree::new(&all, ["d".to_string(), "e".to_string()], 1);
        tree.changed.insert("e".into());
        let rows = tree.rows();
        let lines = tree.lines(&rows, 2, 60, &|i, _| vec![Span::raw(i.id().to_string())], false);
        let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        println!("{}", text.join("\n"));
        assert_eq!(text.len(), 3, "one line per row");
        assert!(text[0].contains("… › title c"), "{}", text[0]);
        assert!(text[1].contains("├─ title d") && text[1].trim_end().ends_with(" d"));
        assert!(text[2].starts_with("› └─ ✓ title e"), "{}", text[2]);
    }

    #[test]
    fn own_items_in_the_mine_color() {
        style::init("unicode");
        let mut all = items();
        for i in all.iter_mut().filter(|i| ["c", "d"].contains(&i.id().as_str())) {
            i.set_by("jul".into());
        }
        let all = leak(all);
        let mut tree = Tree::new(&all, ["d".to_string(), "e".to_string()], 1);
        tree.accent = Some((None, Color::Reset));
        tree.mine = Some("jul".into());
        let rows = tree.rows();
        let lines = tree.lines(&rows, 9, 60, &|_, _| vec![], false);
        let title = |n: usize| lines[n].spans[1].style;
        let mine = theme::t().mine;
        assert_eq!(title(0).fg, Some(mine), "context row by jul");
        assert!(title(0).add_modifier.contains(Modifier::DIM));
        assert_eq!(title(1).fg, Some(mine), "own open item");
        assert_ne!(title(2).fg, Some(mine), "agent item stays plain");
    }

    #[test]
    fn tags_after_the_title_and_first_to_go_when_narrow() {
        style::init("unicode");
        let mut all = items();
        all[3].append_tags(vec!["doc".into(), "tui".into()]);
        let all = leak(all);
        let mut tree = Tree::new(&all, ["d".to_string()], 0);
        let rows = tree.rows();
        let text = |t: &Tree, w: u16| t.lines(&rows, 0, w, &|_, _| vec![], false)[0].to_string();
        assert!(!text(&tree, 60).contains("#doc"), "off unless asked");
        tree.tags = true;
        assert!(text(&tree, 60).contains("title d #doc #tui"));
        let narrow = text(&tree, 22);
        assert!(!narrow.contains('#') && narrow.contains("title d"), "{}", narrow);
    }
}
