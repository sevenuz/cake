//! one change of a store: its lock, its items, then save and commit

use crate::config::Config;
use crate::store::Store;
use crate::{error, git, out, say, util};
use ratatui::crossterm::style::Stylize;
use std::error::Error;
use std::path::{Path, PathBuf};

/// a store loaded under its lock, which is held until `finish` (or drop)
pub struct StoreSession<'a> {
    pub store: Store,
    root: PathBuf,
    config: &'a Config,
    writes: bool,
    _lock: util::Lock,
}

impl<'a> StoreSession<'a> {
    /// takes the lock (exclusive to write) and loads the store; during an
    /// unresolved merge reads skip conflicted items and writes are refused
    pub fn open(config: &'a Config, root: &Path, writes: bool) -> Result<StoreSession<'a>, Box<dyn Error>> {
        let lock = util::lock(root, writes)?;
        let mut conflicted = vec![];
        if config.git_store(root) && git::merge_in_progress(root)? {
            conflicted = git::conflicted_files(root)?;
            let msg = format!(
                "store has an unresolved merge, conflicted: {}. Resolve, then `cake sync --continue` (or `--abort`).",
                conflicted.join(", ")
            );
            if writes {
                return Err(error::conflict(msg));
            }
            eprintln!("{}", msg.yellow());
        }
        let skip: Vec<PathBuf> = conflicted.iter().map(|f| root.join(f)).collect();
        let store = Store::new_except(root, &skip)?;
        Ok(StoreSession { store, root: root.to_path_buf(), config, writes, _lock: lock })
    }

    /// opens done items with an open task in them again (when writing), records the
    /// agent session on changed items, saves and commits with `message`; the
    /// store for the report
    pub fn finish(mut self, message: &str) -> Result<Store, Box<dyn Error>> {
        let (root, config) = (&self.root, self.config);
        if self.writes {
            for line in self.store.reopen() {
                say!("{}", line);
            }
        }
        if let Some(session) = config.session() {
            self.store.add_session(&session);
        }
        let mut changed = self.store.save()?;
        // the session log rides along with the next commit of items: a commit
        // per hook call (every answer) would flood the history
        let log_dir = root.join("log");
        if !changed.is_empty() && log_dir.is_dir() {
            changed.push(log_dir);
        }
        if config.git_store(root) {
            out::debug(&format!("git commit {:?}: {}", changed, message));
            git::commit(root, &changed, message)?;
        }
        Ok(self.store)
    }
}
