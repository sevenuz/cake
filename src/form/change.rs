//! a change to an item from the form (applied by `crate::actions`), and
//! how the item was before (undo)

use super::*;
pub(super) use crate::actions::{Before, Change};

pub(super) fn before(i: &Item) -> Before {
    Before {
        // a note that is due comes back by its date
        status: i.status().filter(|_| !i.is_back()).map_or("note", |s| s.as_str()).to_string(),
        who: i.assignee().cloned(),
        prio: i.priority(),
        due: i.due().cloned(),
        deadline: i.deadline().cloned(),
        tags: i.tags().clone(),
    }
}
