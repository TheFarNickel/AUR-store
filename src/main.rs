use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;

const APP_ID: &str = "io.github.aur_store.App";

fn main() -> glib::ExitCode {
    let _ = aur_store::ui::runtime();
    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_startup(|_| {
        aur_store::ui::load_css();
    });

    app.connect_activate(|app| {
        if let Some(win) = app.active_window() {
            win.present();
            return;
        }
        aur_store::ui::window::build_window(app);
    });

    app.run()
}
