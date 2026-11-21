//! the form's modules: their names, titles and what works in each

use crate::theme;
use ratatui::style::Color;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Module {
    /// one new item per line into the inbox
    Dump,
    /// what agents did since the last run
    News,
    /// new items and tasks without assignee
    Inbox,
    /// questions for you
    Answer,
    /// finished work you own
    Review,
    /// your tasks
    Mine,
    /// the end tab: every open item of the store
    #[default]
    All,
}

impl Module {
    /// the default order of a form run
    pub const DEFAULT: [Module; 5] = [Module::News, Module::Inbox, Module::Answer, Module::Review, Module::Mine];
    /// every module, in the order the error for an unknown one lists them
    pub const KNOWN: [Module; 7] = [Module::News, Module::Inbox, Module::Answer, Module::Review, Module::Mine, Module::Dump, Module::All];

    pub fn parse(name: &str) -> Option<Module> {
        Module::KNOWN.into_iter().find(|m| m.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Module::Dump => "dump",
            Module::News => "news",
            Module::Inbox => "inbox",
            Module::Answer => "answer",
            Module::Review => "review",
            Module::Mine => "mine",
            Module::All => "all",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Module::Dump => "dump: whatever is on your mind",
            Module::News => "what agents did since your last run",
            Module::Inbox => "inbox: new items and tasks without assignee",
            Module::Answer => "questions for you",
            Module::Review => "finished work to check",
            Module::Mine => "your tasks",
            Module::All => "everything open",
        }
    }

    /// a tree module (not dump)
    pub fn tree(self) -> bool {
        self != Module::Dump
    }

    /// counted in the progress: news is only read, dump has nothing waiting
    pub fn decides(self) -> bool {
        !matches!(self, Module::News | Module::Dump)
    }

    /// modules where the edit line shows and fields can be set
    pub fn edits(self) -> bool {
        matches!(self, Module::Inbox | Module::Mine | Module::All)
    }

    /// the `:` commands of the module besides w and q: the item's fields
    /// (and move in the inbox); answer has none
    pub fn commands(self) -> &'static [&'static str] {
        match self {
            Module::Inbox => &["id", "parent", "due", "deadline", "who", "prio", "est", "tag", "move", "all"],
            Module::Mine | Module::Review | Module::All => &["id", "parent", "due", "deadline", "who", "prio", "est", "tag"],
            // news is read only, answer has its options
            Module::Answer | Module::News | Module::Dump => &[],
        }
    }

    /// the dim hint of the `:` line: an example per command
    pub fn command_hint(self) -> String {
        let example = |c: &str| match c {
            "id" => "id merge-driver",
            "parent" => "parent gekkofs",
            "due" => "due fri",
            "deadline" => "deadline 30.11.",
            "who" => "who ai",
            "prio" => "prio 1",
            "est" => "est 2h",
            "tag" => "tag doc,~old",
            "move" => "move <store>",
            "all" => "all",
            _ => "",
        };
        let mut parts: Vec<&str> = self.commands().iter().map(|c| example(c)).collect();
        parts.extend(["filter doc", "w", "q"]);
        parts.join(" · ")
    }

    /// the mark (None: status mark) and color of the module's open items
    pub fn accent(self) -> (Option<&'static str>, Color) {
        let t = theme::t();
        match self {
            Module::News => (None, t.hint),
            Module::Inbox => (None, t.heading),
            Module::Answer => (Some("?"), t.question),
            Module::Review => (None, t.code),
            Module::Mine => (None, t.doing),
            Module::All | Module::Dump => (None, Color::Reset),
        }
    }

    /// modules with a card under the tree
    pub fn cards(self) -> bool {
        matches!(self, Module::Answer | Module::Review)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_back() {
        for m in Module::KNOWN {
            assert_eq!(Module::parse(m.name()), Some(m));
        }
        assert_eq!(Module::parse("sort"), None);
    }

    #[test]
    fn command_hints_list_only_what_works() {
        assert_eq!(Module::Review.command_hint(), "id merge-driver · parent gekkofs · due fri · deadline 30.11. · who ai · prio 1 · est 2h · tag doc,~old · filter doc · w · q");
        assert_eq!(Module::Inbox.command_hint(), "id merge-driver · parent gekkofs · due fri · deadline 30.11. · who ai · prio 1 · est 2h · tag doc,~old · move <store> · all · filter doc · w · q");
        assert_eq!(Module::Answer.command_hint(), "filter doc · w · q");
    }
}
