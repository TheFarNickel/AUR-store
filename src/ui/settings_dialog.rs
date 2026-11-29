use std::cell::RefCell;
use std::rc::Rc;

use libadwaita as adw;
use libadwaita::prelude::*;

use crate::config::{AppConfig, DefaultSource, HelperPreference, LayoutMode, ThemeMode};

pub fn show_settings_dialog(
    parent: &adw::ApplicationWindow,
    config: Rc<RefCell<AppConfig>>,
    on_change: Rc<dyn Fn(&AppConfig)>,
) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Settings")
        .build();

    let page = adw::PreferencesPage::new();

    let appearance = adw::PreferencesGroup::builder()
        .title("Appearance")
        .description("Customize layout and visual style")
        .build();

    let layout_model = gtk4::StringList::new(&["Sidebar", "Top Tabs"]);
    let layout_row = adw::ComboRow::builder()
        .title("Navigation Layout")
        .subtitle("Applies to both GUI and TUI")
        .model(&layout_model)
        .selected(match config.borrow().layout {
            LayoutMode::Sidebar => 0,
            LayoutMode::TopTabs => 1,
        })
        .build();
    {
        let cfg = Rc::clone(&config);
        let cb = Rc::clone(&on_change);
        layout_row.connect_selected_notify(move |row| {
            let mode = match row.selected() {
                0 => LayoutMode::Sidebar,
                _ => LayoutMode::TopTabs,
            };
            {
                let mut c = cfg.borrow_mut();
                if c.layout == mode {
                    return;
                }
                c.layout = mode;
                let _ = c.save();
            }
            cb(&cfg.borrow());
        });
    }

    let theme_model = gtk4::StringList::new(&["System", "Dark", "Light"]);
    let theme_row = adw::ComboRow::builder()
        .title("Color Theme")
        .subtitle("Follow desktop theme or force Dark / Light")
        .model(&theme_model)
        .selected(match config.borrow().theme {
            ThemeMode::System => 0,
            ThemeMode::Dark => 1,
            ThemeMode::Light => 2,
        })
        .build();
    {
        let cfg = Rc::clone(&config);
        let cb = Rc::clone(&on_change);
        theme_row.connect_selected_notify(move |row| {
            let theme = match row.selected() {
                1 => ThemeMode::Dark,
                2 => ThemeMode::Light,
                _ => ThemeMode::System,
            };
            {
                let mut c = cfg.borrow_mut();
                if c.theme == theme {
                    return;
                }
                c.theme = theme;
                let _ = c.save();
            }
            cb(&cfg.borrow());
        });
    }

    let promo_row = adw::SwitchRow::builder()
        .title("Show Flatstore Recommendation")
        .subtitle("Display subtle companion store card in detail view")
        .active(config.borrow().show_promo)
        .build();
    {
        let cfg = Rc::clone(&config);
        let cb = Rc::clone(&on_change);
        promo_row.connect_active_notify(move |row| {
            let active = row.is_active();
            {
                let mut c = cfg.borrow_mut();
                if c.show_promo == active {
                    return;
                }
                c.show_promo = active;
                let _ = c.save();
            }
            cb(&cfg.borrow());
        });
    }

    appearance.add(&layout_row);
    appearance.add(&theme_row);
    appearance.add(&promo_row);

    let behavior = adw::PreferencesGroup::builder()
        .title("Package Manager & TUI")
        .description("Configure AUR helper and default filters")
        .build();

    let helper_model = gtk4::StringList::new(&["Auto", "paru", "yay", "makepkg"]);
    let helper_row = adw::ComboRow::builder()
        .title("AUR Helper")
        .subtitle("Backend used for building and updating AUR packages")
        .model(&helper_model)
        .selected(match config.borrow().aur_helper {
            HelperPreference::Auto => 0,
            HelperPreference::Paru => 1,
            HelperPreference::Yay => 2,
            HelperPreference::Makepkg => 3,
        })
        .build();
    {
        let cfg = Rc::clone(&config);
        let cb = Rc::clone(&on_change);
        helper_row.connect_selected_notify(move |row| {
            let pref = match row.selected() {
                1 => HelperPreference::Paru,
                2 => HelperPreference::Yay,
                3 => HelperPreference::Makepkg,
                _ => HelperPreference::Auto,
            };
            {
                let mut c = cfg.borrow_mut();
                if c.aur_helper == pref {
                    return;
                }
                c.aur_helper = pref;
                let _ = c.save();
            }
            cb(&cfg.borrow());
        });
    }

    let source_model = gtk4::StringList::new(&["All", "Official", "AUR"]);
    let source_row = adw::ComboRow::builder()
        .title("Default Source Filter")
        .subtitle("Initial source filter when opening AUR Store")
        .model(&source_model)
        .selected(match config.borrow().default_source {
            DefaultSource::All => 0,
            DefaultSource::Official => 1,
            DefaultSource::Aur => 2,
        })
        .build();
    {
        let cfg = Rc::clone(&config);
        let cb = Rc::clone(&on_change);
        source_row.connect_selected_notify(move |row| {
            let src = match row.selected() {
                1 => DefaultSource::Official,
                2 => DefaultSource::Aur,
                _ => DefaultSource::All,
            };
            {
                let mut c = cfg.borrow_mut();
                if c.default_source == src {
                    return;
                }
                c.default_source = src;
                let _ = c.save();
            }
            cb(&cfg.borrow());
        });
    }

    let tui_icons_row = adw::SwitchRow::builder()
        .title("TUI Graphical App Icons")
        .subtitle("Render PNG/SVG icons in supported terminals (Kitty, Foot, Ghostty)")
        .active(config.borrow().tui_icons)
        .build();
    {
        let cfg = Rc::clone(&config);
        let cb = Rc::clone(&on_change);
        tui_icons_row.connect_active_notify(move |row| {
            let active = row.is_active();
            {
                let mut c = cfg.borrow_mut();
                if c.tui_icons == active {
                    return;
                }
                c.tui_icons = active;
                let _ = c.save();
            }
            cb(&cfg.borrow());
        });
    }

    behavior.add(&helper_row);
    behavior.add(&source_row);
    behavior.add(&tui_icons_row);

    page.add(&appearance);
    page.add(&behavior);
    dialog.add(&page);
    dialog.present(Some(parent));
}
