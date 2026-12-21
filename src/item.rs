use crate::error::ParseError;
use crate::util;
use core::fmt;
use serde_yaml_ng::{Mapping, Value};

pub mod merge;
#[cfg(test)]
mod tests;

/// the heading of the history at the end of a body
pub const LOG_HEADING: &str = "## Log";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    /// new, not sorted yet
    Inbox,
    /// to do, has an assignee
    Task,
    /// finished, the owner checks it
    Review,
    Done,
    /// closed without being done: lives in the archive. Not written as a
    /// status, the file keeps the one it had next to `closed`
    Dropped,
}

impl Status {
    /// a status name; `note` (or none) is no status
    pub fn parse(s: &str) -> Result<Option<Status>, String> {
        match s {
            "note" | "none" => Ok(None),
            "inbox" => Ok(Some(Status::Inbox)),
            "task" => Ok(Some(Status::Task)),
            "review" => Ok(Some(Status::Review)),
            "done" => Ok(Some(Status::Done)),
            "dropped" => Ok(Some(Status::Dropped)),
            _ => Err(format!("unknown status '{}', use inbox|note|task|review|done", s)),
        }
    }

    /// not closed: still needs someone (blocks, counts in the score)
    pub fn is_open(&self) -> bool {
        matches!(self, Status::Inbox | Status::Task | Status::Review)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Inbox => "inbox",
            Status::Task => "task",
            Status::Review => "review",
            Status::Done => "done",
            Status::Dropped => "dropped",
        }
    }
}

/// a stretch of tracked time, unix seconds; one per participant may run,
/// their last
#[derive(Clone, PartialEq, Debug)]
pub struct Interval {
    /// a person, or `<person>/<agent>`
    pub who: String,
    pub start: i64,
    /// None while the timer runs
    pub end: Option<i64>,
}

impl Interval {
    /// seconds, a running interval counts until now
    fn seconds(&self) -> i64 {
        self.end.unwrap_or_else(util::timestamp) - self.start
    }
}

#[derive(Clone)]
pub struct Item {
    id: String,
    status: Option<Status>,
    tags: Vec<String>,
    parent: Option<String>,
    blocked_by: Vec<String>,
    timestamp: i64, // creation timestamp
    by: Option<String>, // creator, set once
    sessions: Vec<String>, // agent sessions that changed the item
    commits: Vec<String>, // git commits of the work
    closed: Option<i64>,
    due: Option<String>,
    deadline: Option<String>,
    assignee: Option<String>,
    owner: Option<String>,
    priority: Option<u64>,
    /// expected work, seconds
    estimate: Option<i64>,
    timetrack: Vec<Interval>,
    extra: Mapping,
    content: String,
    children: Vec<String>, // derived by store
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.print_long())
    }
}

/// header keys cake reads itself; every other key is a free field
pub const CORE_KEYS: &[&str] = &[
    "id", "status", "assignee", "owner", "tags", "parent", "blocked_by", "created", "by", "sessions", "commits",
    "closed", "due", "deadline", "prio", "estimate", "time",
];

/// a value from the command line: a number or bool if it reads as one,
/// else text
pub fn field_value(v: &str) -> Value {
    match serde_yaml_ng::from_str::<Value>(v) {
        Ok(x @ (Value::Number(_) | Value::Bool(_))) => x,
        _ => Value::String(v.to_string()),
    }
}

fn err(message: String) -> ParseError {
    ParseError { message }
}

/// a header line: `---`, spaces or tabs after it allowed
fn fence(line: &str) -> bool {
    line.strip_prefix("---").is_some_and(|r| r.chars().all(|c| c == ' ' || c == '\t'))
}

/// (header, body) when `s` opens with a header line and closes it
fn split_front(s: &str) -> Option<(&str, &str)> {
    let mut lines = s.split_inclusive('\n');
    let first = lines.next()?;
    if !first.strip_suffix('\n').is_some_and(fence) {
        return None;
    }
    let mut pos = first.len();
    for line in lines {
        if fence(line.strip_suffix('\n').unwrap_or(line)) {
            let front = &s[first.len()..pos];
            return Some((front.strip_suffix('\n').unwrap_or(front), &s[pos + line.len()..]));
        }
        pos += line.len();
    }
    None
}

/// `s` opens with a header line that no second one closes
pub fn unclosed_header(s: &str) -> bool {
    let s = s.replace("\r\n", "\n");
    fence(s.lines().next().unwrap_or("")) && split_front(&s).is_none()
}

/// a YAML error with lines of the file, not of the header: it starts on
/// the file's second line
fn yaml_error(e: serde_yaml_ng::Error) -> ParseError {
    let text = e.to_string();
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("line ") {
        let (head, tail) = rest.split_at(i + 5);
        out.push_str(head);
        let digits = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        match tail[..digits].parse::<usize>() {
            Ok(n) => out.push_str(&(n + 1).to_string()),
            Err(_) => out.push_str(&tail[..digits]),
        }
        rest = &tail[digits..];
    }
    out.push_str(rest);
    err(out)
}

fn yaml_str(s: &str) -> String {
    if !s.is_empty()
        && s.chars().all(|c| c.is_alphanumeric() || "_-./".contains(c))
        && !s.starts_with(['-', '.'])
    {
        s.to_string()
    } else {
        serde_json::to_string(s).unwrap()
    }
}

fn link(id: &str) -> String {
    serde_json::to_string(&format!("[[{}]]", id)).unwrap()
}

fn unlink(s: &str) -> String {
    s.trim()
        .trim_start_matches("[[")
        .trim_end_matches("]]")
        .to_string()
}

fn list(v: &[String], f: fn(&str) -> String) -> String {
    format!("[{}]", v.iter().map(|s| f(s)).collect::<Vec<_>>().join(", "))
}

fn take_str(m: &mut Mapping, key: &str) -> Result<Option<String>, ParseError> {
    match m.shift_remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => crate::fields::text(&v).map(Some).ok_or_else(|| err(format!("'{}' must be a string", key))),
    }
}

fn take_list(m: &mut Mapping, key: &str) -> Result<Vec<String>, ParseError> {
    match m.shift_remove(key) {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::Sequence(seq)) => seq
            .into_iter()
            .map(|v| match v {
                Value::String(s) => Ok(s),
                Value::Number(n) => Ok(n.to_string()),
                _ => Err(err(format!("'{}' must be a list of strings", key))),
            })
            .collect(),
        Some(Value::String(s)) => Ok(util::split_list(&s)),
        Some(_) => Err(err(format!("'{}' must be a list", key))),
    }
}

/// `time: { jul: [start/end, …], jul/claude-code: […] }`
fn take_timetrack(m: &mut Mapping) -> Result<Vec<Interval>, ParseError> {
    let lists = match m.shift_remove("time") {
        None | Some(Value::Null) => return Ok(vec![]),
        Some(Value::Mapping(lists)) => lists,
        Some(_) => return Err(err("'time' must be lists per participant, as in `jul: [start/end]`".into())),
    };
    let mut out = vec![];
    for (who, list) in lists {
        let who = crate::fields::text(&who).ok_or_else(|| err("'time' has a participant that is no name".into()))?;
        let mut one = Mapping::new();
        one.insert("time".into(), list);
        for interval in take_list(&mut one, "time")? {
            let (start, end) = interval.split_once('/').ok_or(err(format!("invalid interval '{}'", interval)))?;
            let start = util::parse_timestamp(start)?;
            let end = (!end.trim().is_empty()).then(|| util::parse_timestamp(end)).transpose()?;
            out.push(Interval { who: who.clone(), start, end });
            // a running interval is their last one
            if end.is_none() {
                break;
            }
        }
    }
    Ok(out)
}

/// is `who` an agent of `person`
pub fn is_agent_of(who: &str, person: &str) -> bool {
    who.strip_prefix(person).is_some_and(|r| r.starts_with('/'))
}

fn take_time(m: &mut Mapping, key: &str) -> Result<Option<i64>, ParseError> {
    take_str(m, key)?
        .map(|s| util::parse_timestamp(&s))
        .transpose()
}

impl Item {
    pub fn new(id: String, children: Vec<String>, parent: Option<String>, tags: Vec<String>) -> Self {
        Self {
            id,
            status: None,
            tags,
            parent,
            blocked_by: vec![],
            timestamp: util::timestamp(),
            by: None,
            sessions: vec![],
            commits: vec![],
            closed: None,
            due: None,
            deadline: None,
            assignee: None,
            owner: None,
            priority: None,
            estimate: None,
            timetrack: vec![],
            extra: Mapping::new(),
            content: String::new(),
            children,
        }
    }

    /// lenient parsing: missing fields get defaults, malformed fields are errors
    pub fn from_markdown(s: &str, fallback_id: &str, fallback_created: i64) -> Result<Self, ParseError> {
        let s = s.replace("\r\n", "\n");
        let (front, content) = match split_front(&s) {
            Some((f, c)) => (f.to_string(), c.to_string()),
            None => (String::new(), s.clone()),
        };
        let mut m: Mapping = if front.trim().is_empty() {
            Mapping::new()
        } else {
            serde_yaml_ng::from_str(&front).map_err(yaml_error)?
        };
        let id = take_str(&mut m, "id")?.unwrap_or(fallback_id.to_string());
        let status = take_str(&mut m, "status")?
            .map(|s| if s == "dropped" { Err(err("'dropped' is no status, such items are closed in the archive".into())) } else { Status::parse(&s).map_err(err) })
            .transpose()?
            .flatten();
        let assignee = take_str(&mut m, "assignee")?;
        let owner = take_str(&mut m, "owner")?;
        let tags = take_list(&mut m, "tags")?;
        let parent = take_str(&mut m, "parent")?.map(|p| unlink(&p));
        let blocked_by = take_list(&mut m, "blocked_by")?.iter().map(|s| unlink(s)).collect();
        let timestamp = take_time(&mut m, "created")?.unwrap_or(fallback_created);
        let by = take_str(&mut m, "by")?;
        let sessions = take_list(&mut m, "sessions")?;
        let commits = take_list(&mut m, "commits")?;
        let closed = take_time(&mut m, "closed")?;
        let due = take_str(&mut m, "due")?;
        let deadline = take_str(&mut m, "deadline")?;
        // higher first
        let priority = match m.shift_remove("prio") {
            None | Some(Value::Null) => None,
            Some(Value::Number(n)) if n.as_u64().is_some() => n.as_u64().filter(|p| *p > 0),
            Some(_) => return Err(err("'prio' must be a number".to_string())),
        };
        let estimate = match take_str(&mut m, "estimate")? {
            None => None,
            Some(e) => Some(util::parse_duration(&e).map_err(|_| err(format!("'estimate' {} is no duration like 2h30m", e)))?),
        };
        let timetrack = take_timetrack(&mut m)?;
        Ok(Item {
            id,
            status,
            tags,
            parent,
            blocked_by,
            timestamp,
            by,
            sessions,
            commits,
            closed,
            due,
            deadline,
            assignee,
            owner,
            priority,
            estimate,
            timetrack,
            extra: m,
            content,
            children: vec![],
        })
    }

    pub fn to_markdown(&self) -> String {
        let mut s = format!("---\nid: {}\n", yaml_str(&self.id));
        if let Some(st) = self.status {
            s += &format!("status: {}\n", st.as_str());
        }
        if !self.tags.is_empty() {
            s += &format!("tags: {}\n", list(&self.tags, yaml_str));
        }
        if let Some(p) = &self.parent {
            s += &format!("parent: {}\n", link(p));
        }
        if !self.blocked_by.is_empty() {
            s += &format!("blocked_by: {}\n", list(&self.blocked_by, link));
        }
        s += &format!("created: {}\n", util::format_timestamp(self.timestamp));
        if let Some(b) = &self.by {
            s += &format!("by: {}\n", yaml_str(b));
        }
        if !self.commits.is_empty() {
            s += &format!("commits: {}\n", list(&self.commits, yaml_str));
        }
        if !self.sessions.is_empty() {
            s += &format!("sessions: {}\n", list(&self.sessions, yaml_str));
        }
        if let Some(c) = self.closed {
            s += &format!("closed: {}\n", util::format_timestamp(c));
        }
        if let Some(d) = &self.due {
            s += &format!("due: {}\n", yaml_str(d));
        }
        if let Some(d) = &self.deadline {
            s += &format!("deadline: {}\n", yaml_str(d));
        }
        if let Some(a) = &self.assignee {
            s += &format!("assignee: {}\n", yaml_str(a));
        }
        if let Some(o) = &self.owner {
            s += &format!("owner: {}\n", yaml_str(o));
        }
        if let Some(p) = self.priority {
            s += &format!("prio: {}\n", p);
        }
        if let Some(e) = self.estimate {
            s += &format!("estimate: {}\n", util::timestamp_to_hms(e));
        }
        if !self.timetrack.is_empty() {
            s += "time:\n";
            for who in self.participants() {
                s += &format!("  {}:\n", yaml_str(who));
                for t in self.timetrack.iter().filter(|t| t.who == who) {
                    s += &format!(
                        "    - {}/{}\n",
                        util::format_timestamp(t.start),
                        t.end.map(util::format_timestamp).unwrap_or_default()
                    );
                }
            }
        }
        if !self.extra.is_empty() {
            s += &serde_yaml_ng::to_string(&self.extra).unwrap();
        }
        s + "---\n" + &self.content
    }

    /// one meta line (id, status, owner, dates, time, links) above the body
    pub fn print_long(&self) -> String {
        let mut meta = vec![format!("*{}*", self.id)];
        meta.extend(self.meta());
        format!("{}\n\n{}", meta.join(crate::style::g().sep), self.content)
    }

    /// the header line of `print_long` without the id
    pub fn meta(&self) -> Vec<String> {
        let mut meta = vec![self.status().map_or("note", |s| s.as_str()).to_string()];
        if !self.tags.is_empty() {
            meta.push(self.tags.iter().map(|t| format!("#{}", t)).collect::<Vec<_>>().join(" "));
        }
        if let Some(b) = &self.by {
            meta.push(format!("by {}", b));
        }
        meta.push(format!("created {}", util::format_timestamp(self.timestamp)[..16].replace('T', " ")));
        if let Some(c) = self.closed {
            meta.push(format!("closed {}", util::format_timestamp(c)[..16].replace('T', " ")));
        }
        let tracked = self.tracked_seconds();
        if tracked > 0 {
            let running = if self.is_started() { " running" } else { "" };
            meta.push(format!("tracked {}{}", util::timestamp_to_hms(tracked), running));
        }
        if let Some(p) = self.priority {
            meta.push(format!("prio {}", p));
        }
        if let Some(e) = self.estimate {
            meta.push(format!("est {}", util::timestamp_to_hms(e)));
        }
        if !self.commits.is_empty() {
            meta.push(format!("commits {}", self.commits.join(" ")));
        }
        if let Some(d) = &self.due {
            meta.push(format!("due {}", d));
        }
        if let Some(d) = &self.deadline {
            meta.push(format!("deadline {}", d));
        }
        if let Some(a) = &self.assignee {
            meta.push(format!("for {}", a));
        }
        if let Some(o) = &self.owner {
            meta.push(format!("owner {}", o));
        }
        if let Some(p) = &self.parent {
            meta.push(format!("parent {}", p));
        }
        if !self.blocked_by.is_empty() {
            meta.push(format!("blocked by {}", self.blocked_by.join(", ")));
        }
        meta
    }

    pub fn id(&self) -> &String {
        &self.id
    }

    /// a new id; the store fixes everything that points here (Store::rename)
    pub fn set_id(&mut self, id: String) {
        self.id = id;
    }

    pub fn children(&self) -> &Vec<String> {
        &self.children
    }

    pub fn add_child(&mut self, child: &str) {
        if !self.children.iter().any(|c| c == child) {
            self.children.push(child.to_owned());
        }
    }

    pub fn retain_child(&mut self, child: &str) {
        self.children.retain(|s| s != child);
    }

    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }

    pub fn set_parent(&mut self, parent: Option<String>) {
        self.parent = parent;
    }

    pub fn tags(&self) -> &Vec<String> {
        &self.tags
    }

    pub fn append_tags(&mut self, tags: Vec<String>) -> &mut Self {
        for tag in tags {
            if !self.tags.contains(&tag) {
                self.tags.push(tag);
            }
        }
        self
    }

    pub fn remove_tags(&mut self, tags: Vec<String>) {
        self.tags.retain(|tag| !tags.contains(tag));
    }

    pub fn content(&self) -> &String {
        &self.content
    }

    pub fn set_content(&mut self, content: String) {
        self.content = content;
    }

    pub fn closed(&self) -> Option<i64> {
        self.closed
    }

    pub fn timestamp(&self) -> i64 {
        self.timestamp
    }


    pub fn commits(&self) -> &Vec<String> {
        &self.commits
    }

    /// adds commit hashes, each once; `~hash` removes one (e.g. after a
    /// rebase)
    pub fn add_commits(&mut self, hashes: &[String]) {
        for h in hashes {
            match h.strip_prefix('~') {
                Some(rm) => self.commits.retain(|c| c != rm && c != h),
                None if !h.is_empty() && !self.commits.contains(h) => self.commits.push(h.clone()),
                None => (),
            }
        }
    }

    pub fn sessions(&self) -> &Vec<String> {
        &self.sessions
    }

    /// who tracked time, first come first
    pub fn participants(&self) -> Vec<&str> {
        let mut out: Vec<&str> = vec![];
        for t in &self.timetrack {
            if !out.contains(&t.who.as_str()) {
                out.push(&t.who);
            }
        }
        out
    }

    /// everyone's (start, end), a running interval ends now
    pub fn intervals(&self) -> Vec<(i64, i64)> {
        self.intervals_of(|_| true)
    }

    /// (start, end) of the participants `pick` takes
    pub fn intervals_of(&self, pick: impl Fn(&str) -> bool) -> Vec<(i64, i64)> {
        self.timetrack.iter().filter(|t| pick(&t.who)).map(|t| (t.start, t.end.unwrap_or_else(util::timestamp))).collect()
    }

    /// the participants of `intervals`, in the same order
    pub fn workers(&self) -> impl Iterator<Item = &str> {
        self.timetrack.iter().map(|t| t.who.as_str())
    }

    /// who has a running timer
    pub fn running(&self) -> Vec<&str> {
        self.timetrack.iter().filter(|t| t.end.is_none()).map(|t| t.who.as_str()).collect()
    }

    /// seconds the longest running timer runs, None if none does
    pub fn running_seconds(&self) -> Option<i64> {
        self.timetrack.iter().filter(|t| t.end.is_none()).map(Interval::seconds).max()
    }

    /// like `running_seconds`, only the timer of `who`
    pub fn running_seconds_of(&self, who: &str) -> Option<i64> {
        self.timetrack.iter().find(|t| t.end.is_none() && t.who == who).map(Interval::seconds)
    }

    pub fn is_started(&self) -> bool {
        self.timetrack.iter().any(|t| t.end.is_none())
    }

    pub fn start(&mut self, who: &str) -> Result<(), String> {
        if let Some(t) = self.timetrack.iter().find(|t| t.end.is_none() && t.who == who) {
            return Err(format!("{} runs already since {}", self.id, util::format_timestamp(t.start)));
        }
        self.sorted();
        self.timetrack.push(Interval { who: who.to_string(), start: util::timestamp(), end: None });
        self.status = Some(Status::Task);
        self.closed = None;
        Ok(())
    }

    /// whose timers `who` may stop: their own, else those of their agents
    pub fn stoppable(&self, who: &str) -> Vec<String> {
        let running = self.running();
        if running.contains(&who) {
            return vec![who.to_string()];
        }
        running.into_iter().filter(|w| is_agent_of(w, who)).map(String::from).collect()
    }

    pub fn stop(&mut self, who: &str) -> Result<(), String> {
        let stop = self.stoppable(who);
        if stop.is_empty() {
            let others = self.running().join(", ");
            return Err(if others.is_empty() { format!("{} is not running.", self.id) } else { format!("{} runs only for {}.", self.id, others) });
        }
        self.stop_running(|w| stop.iter().any(|s| s == w));
        Ok(())
    }

    /// stops the timers of `person` and their agents, if any run
    pub fn stop_side(&mut self, person: &str) {
        self.stop_running(|w| w == person || is_agent_of(w, person));
    }

    /// ends the running intervals of those `pick` takes
    fn stop_running(&mut self, pick: impl Fn(&str) -> bool) {
        for t in self.timetrack.iter_mut().filter(|t| t.end.is_none() && pick(&t.who)) {
            t.end = Some(util::timestamp());
        }
    }

    pub fn blocked_by(&self) -> &Vec<String> {
        &self.blocked_by
    }

    pub fn by(&self) -> Option<&String> {
        self.by.as_ref()
    }

    pub fn add_session(&mut self, session: &str) {
        if !self.sessions.iter().any(|s| s == session) {
            self.sessions.push(session.to_string());
        }
    }

    pub fn set_by(&mut self, by: String) {
        self.by = Some(by);
    }

    pub fn priority(&self) -> Option<u64> {
        self.priority
    }

    pub fn due(&self) -> Option<&String> {
        self.due.as_ref()
    }

    pub fn deadline(&self) -> Option<&String> {
        self.deadline.as_ref()
    }

    pub fn assignee(&self) -> Option<&String> {
        self.assignee.as_ref()
    }

    pub fn set_assignee(&mut self, a: Option<String>) {
        self.assignee = a;
    }

    pub fn owner(&self) -> Option<&String> {
        self.owner.as_ref()
    }

    /// `user` or their agents look after it: theirs or nobody's
    pub fn is_open_to(&self, user: &str) -> bool {
        self.owner.as_ref().is_none_or(|o| o == user)
    }

    pub fn set_owner(&mut self, o: Option<String>) {
        self.owner = o;
    }

    /// back to a plain note: no status
    /// and no date that would bring it back at once
    pub fn set_note(&mut self) {
        self.stop_running(|_| true);
        if self.due_reached() {
            self.due = None;
        }
        self.status = None;
        self.closed = None;
    }

    /// still needs someone
    pub fn is_open(&self) -> bool {
        self.status().is_some_and(|s| s.is_open())
    }

    /// a task someone began, no timer runs
    pub fn is_paused(&self) -> bool {
        self.status() == Some(Status::Task) && !self.timetrack.is_empty() && !self.is_started()
    }

    /// Dropped for a closed item that is not done, see `restore`; Inbox for
    /// a note that is due
    pub fn status(&self) -> Option<Status> {
        match self.status {
            Some(Status::Done) => self.status,
            _ if self.closed.is_some() => Some(Status::Dropped),
            None if self.due_reached() => Some(Status::Inbox),
            s => s,
        }
    }

    /// the due date is today or over
    fn due_reached(&self) -> bool {
        self.due.as_deref().is_some_and(|d| {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            d.get(..10).is_some_and(|d| d <= today.as_str())
        })
    }

    /// a note back in the inbox because it is due
    pub fn is_back(&self) -> bool {
        self.status.is_none() && self.status() == Some(Status::Inbox)
    }

    /// sorting a note that came back removes the date that brought it
    fn sorted(&mut self) {
        if self.is_back() {
            self.due = None;
        }
    }

    /// a dropped item is again what it was before
    pub fn restore(&mut self) {
        if self.status() == Some(Status::Dropped) {
            self.closed = None;
        }
    }

    /// sets the status: all but task stop a running timer, done and
    /// dropped set `closed`
    pub fn set_status(&mut self, status: Status) {
        self.sorted();
        // the timer only runs while someone works on it
        if status != Status::Task {
            self.stop_running(|_| true);
        }
        if status == Status::Dropped {
            if self.closed.is_none() {
                self.closed = Some(util::timestamp());
            }
            return;
        }
        self.closed = (!status.is_open()).then(util::timestamp);
        self.status = Some(status);
    }

    /// soft target: a date in any form of util::parse_date, stored as YYYY-MM-DD
    pub fn set_due(&mut self, due: Option<String>) -> Result<(), String> {
        self.due = due.map(|d| util::parse_date(&d).map_err(|e| format!("due: {}", e))).transpose()?;
        Ok(())
    }

    /// adds tracked time of `who` for tests: start, end, start, ...; an odd
    /// count leaves the last interval running
    #[cfg(test)]
    pub fn add_time(&mut self, who: &str, t: Vec<i64>) {
        self.timetrack.extend(t.chunks(2).map(|p| Interval { who: who.into(), start: p[0], end: p.get(1).copied() }));
    }

    pub fn estimate(&self) -> Option<i64> {
        self.estimate
    }

    /// a duration like 2h30m, 45m, 1d
    pub fn set_estimate(&mut self, estimate: Option<String>) -> Result<(), String> {
        self.estimate = match estimate {
            None => None,
            Some(e) => match util::parse_duration(&e) {
                Ok(s) if s > 0 => Some(s),
                _ => return Err(format!("estimate: '{}' is no duration like 2h30m", e)),
            },
        };
        Ok(())
    }

    /// hard limit, same forms as `due`
    pub fn set_deadline(&mut self, deadline: Option<String>) -> Result<(), String> {
        self.deadline = deadline.map(|d| util::parse_date(&d).map_err(|e| format!("deadline: {}", e))).transpose()?;
        Ok(())
    }

    /// `- <date> <text>` under the body's `## Log` heading (added at the end
    /// when missing); later lines of `text` are indented under it
    pub fn append_log(&mut self, text: &str) {
        let date = chrono::Local::now().format("%Y-%m-%d");
        let mut lines = text.trim().lines();
        let mut entry = format!("- {} {}", date, lines.next().unwrap_or("").trim_end());
        for l in lines {
            entry.push('\n');
            if !l.trim().is_empty() {
                entry.push_str("  ");
                entry.push_str(l.trim_end());
            }
        }
        let body = self.content.trim_end();
        let has_log = body.lines().any(|l| l.trim_end() == LOG_HEADING);
        self.content = if has_log {
            format!("{}\n{}\n", body, entry)
        } else {
            format!("{}\n\n{}\n{}\n", body, LOG_HEADING, entry)
        };
    }

    pub fn field(&self, key: &str) -> Option<&Value> {
        self.extra.get(key)
    }

    /// all free fields as stored
    pub fn fields(&self) -> &Mapping {
        &self.extra
    }

    fn free_key(key: &str) -> Result<(), String> {
        if key.trim().is_empty() || key.contains(char::is_whitespace) {
            return Err(format!("'{}' is no field name", key));
        }
        if CORE_KEYS.contains(&key) {
            return Err(format!("'{}' is set by its own option, not as a field", key));
        }
        Ok(())
    }

    /// sets a free field, replacing its value
    pub fn set_field(&mut self, key: &str, value: Value) -> Result<(), String> {
        Self::free_key(key)?;
        self.extra.insert(Value::String(key.into()), value);
        Ok(())
    }

    /// numbers are summed, lists get the value appended; a new key becomes
    /// a number (for a number, unless `list`) or a list
    pub fn add_field(&mut self, key: &str, value: Value, list: bool) -> Result<(), String> {
        Self::free_key(key)?;
        let k = Value::String(key.into());
        let new = match (self.extra.shift_remove(&k), value) {
            (None, v @ Value::Number(_)) if !list => v,
            (None, v) => Value::Sequence(vec![v]),
            (Some(Value::Number(a)), Value::Number(b)) => match (a.as_i64(), b.as_i64()) {
                (Some(x), Some(y)) => Value::Number(x.saturating_add(y).into()),
                _ => Value::Number((a.as_f64().unwrap_or(0.0) + b.as_f64().unwrap_or(0.0)).into()),
            },
            (Some(Value::Sequence(mut l)), v) => {
                l.push(v);
                Value::Sequence(l)
            }
            (Some(old), _) => {
                self.extra.insert(k, old);
                return Err(format!("'{}' is neither a number nor a list: use --set", key));
            }
        };
        self.extra.insert(k, new);
        Ok(())
    }

    pub fn unset_field(&mut self, key: &str) -> Result<(), String> {
        Self::free_key(key)?;
        self.extra.shift_remove(key);
        Ok(())
    }

    /// 1 (high) .. 3 (low)
    pub fn set_priority(&mut self, priority: Option<u64>) -> Result<(), String> {
        if priority == Some(0) {
            return Err("prio is a number from 1, higher first".to_string());
        }
        self.priority = priority;
        Ok(())
    }

    pub fn set_blocked_by(&mut self, ids: Vec<String>) {
        self.blocked_by = ids;
    }

    /// first `# heading`, else the first non-empty line
    pub fn title(&self) -> String {
        title_of(&self.content)
    }

    /// tracked time, a running interval counts until now
    pub fn tracked_seconds(&self) -> i64 {
        self.timetrack.iter().map(Interval::seconds).sum()
    }

    /// stored fields plus title, body and time stats; derived relations are added by the store
    pub fn to_json(&self) -> serde_json::Map<String, serde_json::Value> {
        let time: Vec<_> = self
            .timetrack
            .iter()
            .map(|t| {
                serde_json::json!({
                    "who": t.who,
                    "start": util::format_timestamp(t.start),
                    "end": t.end.map(util::format_timestamp),
                })
            })
            .collect();
        let json = serde_json::json!({
            "id": self.id,
            "status": self.status().map(|s| s.as_str()),
            "tags": self.tags,
            "parent": self.parent,
            "blocked_by": self.blocked_by,
            "created": util::format_timestamp(self.timestamp),
            "by": self.by,
            "sessions": self.sessions,
            "commits": self.commits,
            "closed": self.closed.map(util::format_timestamp),
            "due": self.due,
            "deadline": self.deadline,
            "assignee": self.assignee,
            "owner": self.owner,
            "priority": self.priority,
            "estimate": self.estimate,
            "time": time,
            "tracked_seconds": self.tracked_seconds(),
            "running": self.is_started(),
            "fields": serde_json::to_value(&self.extra).unwrap_or_default(),
            "title": self.title(),
            "body": self.content,
            "children": self.children,
        });
        match json {
            serde_json::Value::Object(m) => m,
            _ => unreachable!(),
        }
    }

    /// replaces the item but keeps the derived children
    pub fn set(&mut self, item: Item) {
        let children = std::mem::take(&mut self.children);
        *self = item;
        self.children = children;
    }

    /// the status as written, without what `closed` and a due date make of it
    pub fn stored_status(&self) -> Option<Status> {
        self.status
    }

    /// the intervals of a participant, in order
    pub fn intervals_by(&self, who: &str) -> Vec<&Interval> {
        self.timetrack.iter().filter(|t| t.who == who).collect()
    }

    /// takes the tracked time of `other`
    pub fn set_timetrack_of(&mut self, other: &Item) {
        self.timetrack = other.timetrack.clone();
    }

    /// the fields commands change only through their checks, from `other`:
    /// status, closed, assignee, owner, parent, blockers, dates, time
    pub fn keep_checked_fields(&mut self, other: &Item) {
        self.status = other.status;
        self.closed = other.closed;
        self.assignee = other.assignee.clone();
        self.owner = other.owner.clone();
        self.parent = other.parent.clone();
        self.blocked_by = other.blocked_by.clone();
        self.due = other.due.clone();
        self.deadline = other.deadline.clone();
        self.timetrack = other.timetrack.clone();
    }
}

/// the first `# heading`, else the first non-empty line
pub fn title_of(content: &str) -> String {
    let lines = || content.lines().map(|l| l.trim());
    lines()
        .find_map(|l| l.strip_prefix("# "))
        .or_else(|| lines().find(|l| !l.is_empty()))
        .unwrap_or_default()
        .trim()
        .to_string()
}

