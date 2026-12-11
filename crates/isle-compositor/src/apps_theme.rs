//! Installed apps' theme files rendered from the theme in force, off the loop (`isle-theme`).

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use tracing::{info, warn};

use crate::state::Isle;

/// The render's state: off in the greeter, whose home is not the user's.
#[derive(Default)]
pub struct AppsTheme {
    pub enabled: bool,
    generation: Arc<AtomicU64>,
    running: Arc<Mutex<()>>,
    /// The targets passed over for a file of the user's, by name, for Appearance.
    pub skipped: Vec<String>,
}

fn templates() -> PathBuf {
    std::env::var_os("ISLE_TEMPLATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(isle_theme::TEMPLATES))
}

impl Isle {
    /// Renders the apps' files for the theme in force once changes settle.
    pub fn render_apps_theme(&mut self) {
        if !self.apps_theme.enabled {
            return;
        }
        let (Some(worker), Some(to_loop)) = (self.worker.clone(), self.to_loop.clone()) else {
            return;
        };
        let Some(home) = isle_theme::Home::from_env() else {
            return;
        };
        let generation = self.apps_theme.generation.clone();
        let running = self.apps_theme.running.clone();
        let mine = generation.fetch_add(1, Ordering::SeqCst) + 1;
        let source = self.tokens.clone();
        let appearance = self.shell.theme().appearance.clone();
        worker.spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if generation.load(Ordering::SeqCst) != mine {
                return;
            }
            let report = tokio::task::spawn_blocking(move || {
                let _one = running.lock().unwrap_or_else(|e| e.into_inner());
                let context = isle_theme::Context::new(&source, &appearance);
                let flags = isle_theme::flags_files(&[PathBuf::from("/usr/bin")]);
                isle_theme::apply(
                    &templates(),
                    &home,
                    &context,
                    &flags,
                    &mut isle_theme::System,
                )
            })
            .await;
            let Ok(report) = report else { return };
            for (target, why) in &report.failed {
                warn!(target, "an app's theme file was not written: {why}");
            }
            if !report.written.is_empty() {
                info!(files = report.written.len(), "apps' theme files written");
            }
            let mut skipped: Vec<String> = report.skipped.into_iter().map(|(t, _)| t).collect();
            skipped.dedup();
            to_loop.post(move |state| {
                if state.isle.apps_theme.skipped != skipped {
                    state.isle.apps_theme.skipped = skipped;
                    state.isle.notify(crate::worker::Event::ThemeChanged);
                }
            });
        });
    }
}
