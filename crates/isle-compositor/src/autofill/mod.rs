//! Passwords and AutoFill: the icon and list under a field, ⌘\ and the vault behind them
//! (`platform.md`, Passwords and AutoFill).

pub mod atspi;
pub mod field;
pub mod spotlight;
pub mod vault;

use std::{sync::Arc, time::Instant};

use isle_vault::{EntryId, list::List};
use smithay::{
    backend::input::ButtonState,
    utils::{Logical, Point},
};
use tokio::sync::mpsc::UnboundedSender;

use crate::state::State;

#[derive(Default)]
pub struct AutoFill {
    pub vault: Option<UnboundedSender<vault::Ask>>,
    pub list: Arc<List>,
    pub open: Option<field::Open>,
    /// The field focus last left, to place it again when focus returns with no click.
    pub left: Option<field::Left>,
    /// A fill fetched while its field was away, as behind the gate's prompt.
    pub waiting: Option<field::Waiting>,
    /// The last focus AT-SPI reported.
    pub focused: Option<atspi::Focused>,
    /// Processes whose extents once missed their field's caret or the click that focused it.
    pub misplaced: std::collections::HashSet<u32>,
    pub last_press: Option<(Point<f64, Logical>, Instant)>,
    /// The last email fill: its window, entry and time.
    pub just_used: Option<(u64, EntryId, Instant)>,
    /// Buttons pressed on the surface, whose releases it takes too.
    pub buttons: std::collections::HashSet<u32>,
    /// The window ⌘\ opened Spotlight over, while it is open.
    pub fill_for: Option<spotlight::FillFor>,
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
        self.autofill_reread();
    }

    pub fn autofill_json(&self) -> String {
        let a = &self.isle.autofill;
        let list = &a.list;
        let open = a.open.as_ref().map(|o| {
            serde_json::json!({
                "kind": format!("{:?}", o.kind),
                "app": o.app_name,
                "placed": match o.place {
                    Some(field::Place::Field(r)) => serde_json::json!({"field": [r.loc.x, r.loc.y, r.size.w, r.size.h]}),
                    Some(field::Place::Click(p)) => serde_json::json!({"click": [p.x, p.y]}),
                    Some(field::Place::Caret(r)) => serde_json::json!({"caret": [r.loc.x, r.loc.y, r.size.w, r.size.h]}),
                    None => serde_json::Value::Null,
                },
                "entries": o.entries.iter().filter_map(|id| list.get(id)).map(|e| e.title.clone()).collect::<Vec<_>>(),
                "just_used": o.just_used.as_ref().and_then(|id| list.get(id)).map(|e| e.title.clone()),
                "list_open": o.list_open,
                "selected": o.selected,
                "menu": o.menu,
                "icon": o.drawn.filter(|_| matches!(o.place, Some(field::Place::Field(_)))).map(|(i, _)| [i.0, i.1]),
                "prompt": o.drawn.filter(|_| matches!(o.place, Some(field::Place::Click(_) | field::Place::Caret(_)))).map(|(p, _)| [p.0, p.1]),
                "list": o.drawn.map(|(_, l)| [l.0, l.1]),
            })
        });
        serde_json::json!({
            "listed": list.entries().count(),
            "open": open,
            "shown": self.isle.shell.is_open("autofill"),
        })
        .to_string()
    }

    /// The surface under `at` and `at` in its own coordinates.
    fn autofill_under(
        &self,
        at: Point<f64, Logical>,
    ) -> Option<(isle_shell::ShellFocus, Point<f64, Logical>)> {
        self.isle.autofill.open.as_ref()?;
        let output = self.isle.space.output_under(at).next()?;
        let origin = self.isle.space.output_geometry(output)?.loc.to_f64();
        self.isle
            .shell
            .focus_at(output, isle_shell::Layer::Keyboard, at - origin)
            .filter(|(f, _)| self.isle.shell.name_of(f) == Some("autofill"))
            .map(|(focus, loc)| (focus, at - origin - loc))
    }

    /// A button on the icon or list reaches it ahead of grabs, never as a click outside and
    /// never moving focus (B202); true when it took the button.
    pub fn autofill_button(&mut self, button: u32, state: ButtonState) -> bool {
        let at = self.isle.seat.get_pointer().unwrap().current_location();
        match state {
            ButtonState::Pressed => {
                let Some((focus, local)) = self.autofill_under(at) else {
                    self.autofill_press(at);
                    return false;
                };
                self.isle.autofill.buttons.insert(button);
                self.isle.shell.pointer_motion(&focus, local);
                self.isle.shell.pointer_button(&focus, button, true);
                self.dispatch_shell();
                true
            }
            ButtonState::Released => {
                if !self.isle.autofill.buttons.remove(&button) {
                    return false;
                }
                if let Some((focus, _)) = self.autofill_under(at) {
                    self.isle.shell.pointer_button(&focus, button, false);
                }
                self.dispatch_shell();
                true
            }
        }
    }
}
