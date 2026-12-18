//! what changes when an agent runs cake (config `agent_env` names it):
//! the documented commands only, and no new work while the reviews are full

use crate::commands::reviews_full;
use crate::config::Config;
use crate::selector::Selector;
use crate::store::Store;
use crate::{error, form};
use std::error::Error;

pub struct Policy {
    /// the agent running cake, None for a human
    agent: Option<String>,
    /// a cake call from the form
    plain: bool,
    /// the user's own `max_review`
    max_review: i64,
}

impl Policy {
    pub fn new(config: &Config) -> Policy {
        Policy { agent: config.agent(), plain: std::env::var_os(form::PLAIN_ENV).is_some(), max_review: config.max_review }
    }

    /// agents and the form get the documented built-ins, no aliases that
    /// override them
    pub fn builtin_only(&self) -> bool {
        self.agent.is_some() || self.plain
    }

    /// an agent starts no work while the reviews are full
    pub fn check_start(&self, store: &Store, user: &str) -> Result<(), Box<dyn Error>> {
        if self.agent.is_none() {
            return Ok(());
        }
        match reviews_full(store, Config::store(store.root())?.max_review.unwrap_or(self.max_review), user) {
            Some(msg) => Err(error::coded("waiting_for_review", msg)),
            None => Ok(()),
        }
    }

    /// `ready` for an agent: its own tasks and those for any agent, unless
    /// assignees are given; Some(reason) while the reviews are full, then
    /// nothing is ready
    pub fn ready_selector(&self, selector: &mut Selector, store: &Store, user: &str) -> Result<Option<String>, Box<dyn Error>> {
        let Some(agent) = &self.agent else {
            return Ok(None);
        };
        if selector.assignee.is_empty() {
            selector.assignee = vec![agent.clone(), "ai".into()];
        }
        Ok(reviews_full(store, Config::store(store.root())?.max_review.unwrap_or(self.max_review), user))
    }
}
