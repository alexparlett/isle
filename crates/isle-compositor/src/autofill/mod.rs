//! Passwords and AutoFill: the icon and list under a field, ⌘\ and the vault behind them
//! (`platform.md`, Passwords and AutoFill).

pub mod vault;

use std::sync::Arc;

use isle_vault::list::List;
use tokio::sync::mpsc::UnboundedSender;

use crate::state::State;

#[derive(Default)]
pub struct AutoFill {
    pub vault: Option<UnboundedSender<vault::Ask>>,
    pub list: Arc<List>,
}

impl AutoFill {
    pub fn ask(&self, ask: vault::Ask) {
        if let Some(tx) = &self.vault {
            let _ = tx.send(ask);
        }
    }
}

impl State {
    pub fn autofill_list_changed(&mut self, list: Arc<List>) {
        self.isle.autofill.list = list;
    }
}
