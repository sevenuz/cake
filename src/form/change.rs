//! a change to an item from the form (applied by `crate::actions`), and
//! how the item was before (undo)

use super::*;
pub(super) use crate::actions::{Before, Change};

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
