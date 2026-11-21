//! a change to an item from the form, and how it was before (undo)

use super::*;

/// an item before this run's first change, for undo
#[derive(Clone, Debug)]
pub(super) struct Before {
    status: String,
    who: Option<String>,
    prio: Option<u64>,
    due: Option<String>,
    deadline: Option<String>,
    tags: Vec<String>,
}

pub(super) fn tags_of(i: &Value) -> Vec<String> {
    i["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).map(String::from).collect()
}

pub(super) fn before(i: &Value) -> Before {
    Before {
        status: i["status"].as_str().unwrap_or("note").to_string(),
        who: i["assignee"].as_str().map(String::from),
        prio: i["priority"].as_u64(),
        due: i["due"].as_str().map(String::from),
        deadline: i["deadline"].as_str().map(String::from),
        tags: tags_of(i),
    }
}

/// one change to an item, through cake calls
#[derive(Debug)]
pub(super) enum Change {
    Status(&'static str),
    Who(Option<String>),
    Prio(Option<u64>),
    Due(Option<String>),
    Deadline(Option<String>),
    /// `a,~b` as for `cake edit --tag`
    Tags(String),
    /// expected work, `-` clears
    Est(String),
    Move(String),
    /// a new id; children, blockers and links follow
    Rename(String),
    /// under another item, `-` the top level
    Parent(String),
    Timer(bool),
    /// news: back to you; a started item waits as a task
    Hold,
    /// answer: an option's text or own words
    Answer(String),
    /// review, not ok yet: back to the user as a task tagged discuss, with
    /// what bothers them (may be empty)
    Talk(String),
    Undo(Before),
}

/// a field set on an inbox item makes it a task first, with the default who
pub(super) fn apply(cake: &Cake, item: &Value, change: &Change, user: &str, sort_who: Option<&str>) -> Result<String, Box<dyn Error>> {
    let id = str_of(item, "id");
    let to_task = |cake: &Cake| -> Result<(), Box<dyn Error>> {
        if str_of(item, "status") == "inbox" {
            cake.call(&["set", "task", id])?;
            if let (true, Some(w)) = (item["assignee"].is_null(), sort_who) {
                cake.call(&["edit", id, "--assignee", w])?;
            }
        }
        Ok(())
    };
    let opt = |v: &Option<String>| v.clone().unwrap_or("-".into());
    Ok(match change {
        Change::Status("task") => {
            to_task(cake)?;
            String::new()
        }
        Change::Status(s) => {
            cake.call(&["set", s, id])?;
            String::new()
        }
        Change::Who(w) => {
            to_task(cake)?;
            cake.call(&["edit", id, "--assignee", &opt(w)])?;
            String::new()
        }
        Change::Talk(text) => {
            // the body keeps the work so far (the review note above); this
            // line says what bothers the user
            let head = format!("discuss ({})", user);
            let line = if text.trim().is_empty() { head } else { format!("{}: {}", head, text.trim()) };
            cake.call(&["set", "task", id, "-m", &line])?;
            cake.call(&["edit", id, "--tag", "discuss", "--assignee", user])?;
            "to discuss".into()
        }
        Change::Est(e) => {
            cake.call(&["edit", id, "--est", e])?;
            String::new()
        }
        Change::Tags(t) => {
            cake.call(&["edit", id, "--tag", t])?;
            String::new()
        }
        Change::Prio(p) => {
            to_task(cake)?;
            cake.call(&["edit", id, "--prio", &p.unwrap_or(0).to_string()])?;
            String::new()
        }
        Change::Due(d) => {
            to_task(cake)?;
            cake.call(&["edit", id, "--due", &opt(d)])?;
            String::new()
        }
        Change::Deadline(d) => {
            to_task(cake)?;
            cake.call(&["edit", id, "--deadline", &opt(d)])?;
            String::new()
        }
        Change::Parent(p) => {
            cake.call(&["edit", id, "--parent", p])?;
            if p == "-" { "at the top level".into() } else { format!("under {}", p) }
        }
        Change::Rename(new) => {
            cake.call(&["rename", id, new])?;
            format!("now {}", new)
        }
        Change::Move(to) => {
            cake.call(&["mv", id, "--to-store", to])?;
            format!("moved to {}", to)
        }
        Change::Timer(start) => {
            cake.call(&[if *start { "start" } else { "stop" }, id])?;
            String::new()
        }
        Change::Hold => {
            cake.call(&["edit", id, "--assignee", user])?;
            if str_of(item, "status") == "doing" {
                cake.call(&["set", "task", id])?;
            }
            "stopped: back to you".into()
        }
        Change::Answer(text) => {
            cake.call(&["set", "done", id, "-m", &format!("answer: {}", text)])?;
            text.clone()
        }
        Change::Undo(b) => {
            cake.call(&["set", &b.status, id])?;
            let (prio, due, deadline) = (b.prio.unwrap_or(0).to_string(), opt(&b.due), opt(&b.deadline));
            cake.call(&["edit", id, "--assignee", &opt(&b.who), "--prio", &prio, "--due", &due, "--deadline", &deadline])?;
            let now = tags_of(item);
            let tags: Vec<String> = b.tags.iter().cloned().chain(now.iter().filter(|t| !b.tags.contains(t)).map(|t| format!("~{}", t))).collect();
            if !tags.is_empty() {
                cake.call(&["edit", id, "--tag", &tags.join(",")])?;
            }
            String::new()
        }
    })
}
