//! Keychain: saved logins, Wi-Fi passwords, app secrets and SSH keys under one search
//! (`docs/design/apps.md` Keychain; `p1/structure/keychain.md`).

mod copy;
mod detail;
mod edit;
mod generator_view;
mod list;
mod model;
mod settings;
mod sheets;
mod sidebar;
mod ssh_sheets;
mod state;
mod store;
#[cfg(test)]
mod tests;
mod window;

use std::{cell::Cell, rc::Rc};

use isle_app::{AppHandle, Delegate, Request, Spec, WindowKey, WindowSpec};

const SPEC: Spec = Spec {
    id: settings::APP,
    title: "Keychain",
    size: (1000.0, 640.0),
    min_size: (560.0, 400.0),
    max_size: None,
    traffic_light_inset: (0.0, 10.0),
    preferences: true,
    backdrop: None,
    drops: &[],
};

/// What the app keeps above its windows: the copy waiting to be withdrawn, and the windows.
#[derive(Clone, Default)]
pub struct Shared {
    pub copies: copy::Copies,
    main: Rc<Cell<Option<WindowKey>>>,
    settings: Rc<Cell<Option<WindowKey>>>,
    /// The app AutoFill opened Keychain for, by its id and name.
    pub autofill_for: Rc<std::cell::RefCell<Option<(String, String)>>>,
}

/// The app `--autofill-for <id>` names: its id and its entry's name.
fn autofill_for(request: &Request) -> Option<(String, String)> {
    let Request::Open { uris, .. } = request else {
        return None;
    };
    let [flag, id] = uris.as_slice() else {
        return None;
    };
    if flag != "--autofill-for" || id.is_empty() {
        return None;
    }
    let index = isle_apps::Index::scan(&isle_apps::Index::data_dirs());
    let name = index
        .get(&index.resolve(id))
        .map(|e| e.name.clone())
        .unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_owned());
    Some((id.clone(), name))
}

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.main, &other.main)
    }
}

impl Shared {
    pub fn open_settings(&self, app: &AppHandle) {
        if self
            .settings
            .get()
            .is_some_and(|k| app.windows().contains(&k))
        {
            return;
        }
        let spec = WindowSpec::new("Keychain Settings", (480., 200.), (420., 160.));
        self.settings
            .set(Some(app.open(spec, settings::SettingsWindow)));
    }
}

struct Keychain(Shared);

impl Delegate for Keychain {
    fn request(&self, app: &AppHandle, request: Request) {
        if matches!(&request, Request::Action { name, .. } if name == isle_app::SERVICE) {
            return;
        }
        let token = request.token().map(str::to_owned);
        let mut open = self.0.main.get().filter(|k| app.windows().contains(k));
        if let Some(for_app) = autofill_for(&request) {
            *self.0.autofill_for.borrow_mut() = Some(for_app);
            // The window reads the app as it opens.
            if let Some(key) = open.take() {
                app.close(key);
            }
        }
        match open {
            Some(key) => {
                if let Some(token) = token {
                    app.activate(key, &token);
                }
            }
            None => {
                let spec = WindowSpec::main(app.spec()).token(token);
                let key = app.open(
                    spec,
                    window::KeychainWindow {
                        shared: self.0.clone(),
                    },
                );
                self.0.main.set(Some(key));
            }
        }
    }

    /// A copy waiting to be withdrawn keeps the process after its windows close; it ends at
    /// the withdrawal (choice 18).
    fn quit(&self, app: &AppHandle) -> bool {
        if !self.0.copies.waiting() {
            return true;
        }
        for key in app.windows() {
            app.close(key);
        }
        false
    }
}

fn main() {
    isle_app::init_logging("isle_keychain");
    isle_app::run_with(SPEC, Keychain(Shared::default()));
}
