//! `adv-gui` — the egui desktop front end. See `GUIDE.md`.

use adv_app::{AppCore, AppOptions};
use adv_auth::CredentialStore;
use adv_gui::app::{THEME_KEY, kind_registry};
use adv_gui::{AdvApp, AuthStatus};
use std::sync::{Arc, OnceLock};

fn main() -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("adv").with_inner_size([1400.0, 900.0]),
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "adv",
        options,
        Box::new(move |cc| {
            // The waker runs on the engine thread; it reads the context set here.
            let ctx_cell: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
            let _ = ctx_cell.set(cc.egui_ctx.clone());
            let starter = Box::new(move |project| {
                let cell = ctx_cell.clone();
                let waker: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                    if let Some(c) = cell.get() {
                        c.request_repaint();
                    }
                });
                AppCore::start(project, AppOptions { waker: Some(waker), kinds: Some(kind_registry()), offline: false })
            });
            let mut app = AdvApp::new(cwd, starter);
            if let Some(theme) = cc.storage.and_then(|s| s.get_string(THEME_KEY)) {
                app.set_dark(theme != "light");
            }
            // One quick look at the credential store (env / file / keyring) at startup.
            let status = match adv_auth::DefaultStore::default().load(adv_core::EventId::AOC) {
                Ok(Some(c)) => AuthStatus::TokenFound(format!("{:?}", c.source)),
                Ok(None) => AuthStatus::Required,
                Err(_) => AuthStatus::Unknown,
            };
            app.set_auth_status(status);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe: {e}"))
}
