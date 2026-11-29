use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::backend::aur::AurClient;
use crate::backend::featured::Category;
use crate::backend::runner::{active_helper_name, TaskRunnerHandle};
use crate::config::{AppConfig, LayoutMode, ThemeMode};
use crate::model::TaskEvent;
use crate::ui::installed_page::InstalledPage;
use crate::ui::runtime;
use crate::ui::search_page::SearchPage;
use crate::ui::settings_dialog::show_settings_dialog;
use crate::ui::task_drawer::TaskDrawer;
use crate::ui::updates_page::UpdatesPage;

const APP_ICON_BYTES: &[u8] = include_bytes!("../../assets/aur-store.png");

fn apply_theme(theme: ThemeMode) {
    let scheme = match theme {
        ThemeMode::System => adw::ColorScheme::Default,
        ThemeMode::Dark => adw::ColorScheme::ForceDark,
        ThemeMode::Light => adw::ColorScheme::ForceLight,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
}

fn category_icon(cat: Category) -> &'static str {
    match cat {
        Category::All => "view-grid-symbolic",
        Category::Browsers => "web-browser-symbolic",
        Category::Development => "utilities-terminal-symbolic",
        Category::Gaming => "input-gaming-symbolic",
        Category::Media => "applications-multimedia-symbolic",
        Category::ChatOffice => "mail-unread-symbolic",
        Category::Utilities => "applications-utilities-symbolic",
    }
}

fn build_sidebar_button(
    icon_name: &str,
    label: &str,
    badge: Option<&gtk4::Label>,
) -> gtk4::ToggleButton {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);

    let text = gtk4::Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_hexpand(true);

    row.append(&icon);
    row.append(&text);
    if let Some(b) = badge {
        row.append(b);
    }

    let btn = gtk4::ToggleButton::new();
    btn.set_child(Some(&row));
    btn.add_css_class("flat");
    btn.add_css_class("sidebar-nav-btn");
    btn
}

pub fn build_window(app: &adw::Application) {
    let initial_config = AppConfig::load();
    apply_theme(initial_config.theme);

    let config = Rc::new(RefCell::new(initial_config.clone()));
    let aur = Arc::new(AurClient::new().expect("failed to initialize AUR HTTP client"));
    let (runner, event_rx) = TaskRunnerHandle::spawn(runtime().handle());
    runner.set_helper_preference(initial_config.aur_helper);

    let toast_overlay = adw::ToastOverlay::new();
    let toast_overlay_ref = toast_overlay.clone();
    let on_toast: Rc<dyn Fn(String)> = Rc::new(move |msg: String| {
        let toast = adw::Toast::new(&msg);
        toast.set_use_markup(false);
        toast.set_timeout(4);
        toast_overlay_ref.add_toast(toast);
    });

    let view_stack = adw::ViewStack::new();
    view_stack.set_vexpand(true);
    view_stack.set_hexpand(true);

    let is_top_tabs = initial_config.layout == LayoutMode::TopTabs;
    let search_page = SearchPage::new(
        Arc::clone(&aur),
        runner.clone(),
        Rc::clone(&on_toast),
        initial_config.default_source.to_source_filter(),
        is_top_tabs,
        initial_config.show_promo,
    );
    let installed_page = InstalledPage::new(
        Arc::clone(&aur),
        runner.clone(),
        Rc::clone(&on_toast),
        initial_config.show_promo,
    );

    view_stack.add_titled_with_icon(
        search_page.widget(),
        Some("search"),
        "Search",
        "system-search-symbolic",
    );
    view_stack.add_titled_with_icon(
        installed_page.widget(),
        Some("installed"),
        "Installed",
        "package-x-generic-symbolic",
    );

    let updates_placeholder = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let updates_stack_page = view_stack.add_titled_with_icon(
        &updates_placeholder,
        Some("updates"),
        "Updates",
        "software-update-available-symbolic",
    );

    let sidebar_updates_badge = gtk4::Label::new(None);
    sidebar_updates_badge.add_css_class("sidebar-badge");
    sidebar_updates_badge.set_visible(false);

    let updates_stack_page_clone = updates_stack_page.clone();
    let sidebar_badge_clone = sidebar_updates_badge.clone();
    let on_badge: Rc<dyn Fn(u32)> = Rc::new(move |count| {
        updates_stack_page_clone.set_badge_number(count);
        updates_stack_page_clone.set_needs_attention(count > 0);
        if count > 0 {
            sidebar_badge_clone.set_text(&count.to_string());
            sidebar_badge_clone.set_visible(true);
        } else {
            sidebar_badge_clone.set_visible(false);
        }
    });

    let updates_page = UpdatesPage::new(
        Arc::clone(&aur),
        runner.clone(),
        Rc::clone(&on_toast),
        on_badge,
    );
    updates_placeholder.append(updates_page.widget());

    let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar.set_width_request(216);
    sidebar.set_margin_top(12);
    sidebar.set_margin_bottom(12);
    sidebar.set_margin_start(10);
    sidebar.set_margin_end(10);

    let brand_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    brand_row.set_margin_start(6);
    brand_row.set_margin_bottom(6);
    if let Ok(tex) = gtk4::gdk::Texture::from_bytes(&glib::Bytes::from_static(APP_ICON_BYTES)) {
        let logo = gtk4::Image::from_paintable(Some(&tex));
        logo.set_pixel_size(28);
        brand_row.append(&logo);
    }
    let brand_title = gtk4::Label::new(Some("AUR Store"));
    brand_title.add_css_class("title-4");
    brand_row.append(&brand_title);
    sidebar.append(&brand_row);

    let nav_heading = gtk4::Label::new(Some("STORE"));
    nav_heading.add_css_class("sidebar-section-title");
    nav_heading.set_xalign(0.0);
    sidebar.append(&nav_heading);

    let nav_search = build_sidebar_button("system-search-symbolic", "Explore", None);
    nav_search.set_active(true);
    let nav_installed = build_sidebar_button("package-x-generic-symbolic", "Installed", None);
    nav_installed.set_group(Some(&nav_search));
    let nav_updates = build_sidebar_button(
        "software-update-available-symbolic",
        "Updates",
        Some(&sidebar_updates_badge),
    );
    nav_updates.set_group(Some(&nav_search));

    sidebar.append(&nav_search);
    sidebar.append(&nav_installed);
    sidebar.append(&nav_updates);

    let cat_heading = gtk4::Label::new(Some("CATEGORIES"));
    cat_heading.add_css_class("sidebar-section-title");
    cat_heading.set_xalign(0.0);
    sidebar.append(&cat_heading);

    let sidebar_toggle_btn = gtk4::ToggleButton::new();
    sidebar_toggle_btn.set_icon_name("sidebar-show-symbolic");
    sidebar_toggle_btn.set_tooltip_text(Some("Toggle sidebar"));
    sidebar_toggle_btn.set_active(false);
    sidebar_toggle_btn.set_visible(!is_top_tabs);

    let cat_list = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
    let mut first_cat: Option<gtk4::ToggleButton> = None;
    for &cat in Category::ALL {
        let btn = build_sidebar_button(category_icon(cat), cat.label(), None);
        if let Some(ref first) = first_cat {
            btn.set_group(Some(first));
        } else {
            btn.set_active(true);
            first_cat = Some(btn.clone());
        }
        let sp = search_page.clone();
        let vs = view_stack.clone();
        let ns = nav_search.clone();
        let stb = sidebar_toggle_btn.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                vs.set_visible_child_name("search");
                if !ns.is_active() {
                    ns.set_active(true);
                }
                sp.select_category(cat);
                stb.set_active(false);
            }
        });
        cat_list.append(&btn);
    }

    let cat_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&cat_list)
        .build();
    sidebar.append(&cat_scroll);

    let sidebar_footer = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar_footer.add_css_class("sidebar-footer");

    let helper_label = gtk4::Label::new(Some(&format!(
        "Backend: {}",
        active_helper_name(initial_config.aur_helper)
    )));
    helper_label.add_css_class("dim-label");
    helper_label.add_css_class("caption");
    helper_label.set_xalign(0.0);
    helper_label.set_margin_start(10);

    let sidebar_settings_btn = gtk4::Button::new();
    let s_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    s_row.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    let s_lbl = gtk4::Label::new(Some("Settings"));
    s_lbl.set_xalign(0.0);
    s_row.append(&s_lbl);
    sidebar_settings_btn.set_child(Some(&s_row));
    sidebar_settings_btn.add_css_class("flat");
    sidebar_settings_btn.add_css_class("sidebar-nav-btn");

    sidebar_footer.append(&helper_label);
    sidebar_footer.append(&sidebar_settings_btn);
    sidebar.append(&sidebar_footer);

    let sidebar_wrap = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    sidebar_wrap.add_css_class("sidebar-pane");
    sidebar_wrap.set_hexpand(false);
    sidebar_wrap.set_width_request(240);
    sidebar_wrap.append(&sidebar);

    let switcher = adw::ViewSwitcher::builder()
        .stack(&view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    switcher.set_visible(is_top_tabs);

    let header_title_stack = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    header_title_stack.append(&switcher);

    let header_settings_btn = gtk4::Button::from_icon_name("emblem-system-symbolic");
    header_settings_btn.set_tooltip_text(Some("Settings"));

    let header = adw::HeaderBar::new();
    header.pack_start(&sidebar_toggle_btn);
    header.set_title_widget(Some(&header_title_stack));
    header.pack_end(&header_settings_btn);

    let task_drawer = TaskDrawer::new(runner.clone());

    let content_col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content_col.set_hexpand(true);
    content_col.append(&view_stack);
    content_col.append(task_drawer.widget());

    let split_view = adw::OverlaySplitView::builder()
        .collapsed(true)
        .show_sidebar(false)
        .min_sidebar_width(240.0)
        .max_sidebar_width(260.0)
        .sidebar(&sidebar_wrap)
        .content(&content_col)
        .build();

    sidebar_toggle_btn
        .bind_property("active", &split_view, "show-sidebar")
        .bidirectional()
        .sync_create()
        .build();

    {
        let vs = view_stack.clone();
        let sv = split_view.clone();
        nav_search.connect_toggled(move |b| {
            if b.is_active() {
                vs.set_visible_child_name("search");
                sv.set_show_sidebar(false);
            }
        });
    }
    {
        let vs = view_stack.clone();
        let sv = split_view.clone();
        nav_installed.connect_toggled(move |b| {
            if b.is_active() {
                vs.set_visible_child_name("installed");
                sv.set_show_sidebar(false);
            }
        });
    }
    {
        let vs = view_stack.clone();
        let sv = split_view.clone();
        nav_updates.connect_toggled(move |b| {
            if b.is_active() {
                vs.set_visible_child_name("updates");
                sv.set_show_sidebar(false);
            }
        });
    }

    toast_overlay.set_child(Some(&split_view));

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&toast_overlay));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("AUR Store")
        .icon_name("aur-store")
        .default_width(1160)
        .default_height(740)
        .content(&toolbar_view)
        .build();

    let on_config_changed: Rc<dyn Fn(&AppConfig)> = {
        let split_view_c = split_view.clone();
        let sidebar_btn_c = sidebar_toggle_btn.clone();
        let switcher_c = switcher.clone();
        let search_c = search_page.clone();
        let installed_c = installed_page.clone();
        let helper_lbl_c = helper_label.clone();
        let runner_c = runner.clone();
        Rc::new(move |cfg: &AppConfig| {
            apply_theme(cfg.theme);
            let use_sidebar = cfg.layout == LayoutMode::Sidebar;
            sidebar_btn_c.set_visible(use_sidebar);
            if !use_sidebar {
                split_view_c.set_show_sidebar(false);
            }
            switcher_c.set_visible(!use_sidebar);
            search_c.set_inline_categories_visible(!use_sidebar);
            search_c.set_show_promo(cfg.show_promo);
            installed_c.set_show_promo(cfg.show_promo);
            runner_c.set_helper_preference(cfg.aur_helper);
            helper_lbl_c.set_text(&format!(
                "Backend: {}",
                active_helper_name(cfg.aur_helper)
            ));
        })
    };

    {
        let win_c = window.clone();
        let cfg_c = Rc::clone(&config);
        let cb_c = Rc::clone(&on_config_changed);
        header_settings_btn.connect_clicked(move |_| {
            show_settings_dialog(&win_c, Rc::clone(&cfg_c), Rc::clone(&cb_c));
        });
    }
    {
        let win_c = window.clone();
        let cfg_c = Rc::clone(&config);
        let cb_c = Rc::clone(&on_config_changed);
        let sv_c = split_view.clone();
        sidebar_settings_btn.connect_clicked(move |_| {
            sv_c.set_show_sidebar(false);
            show_settings_dialog(&win_c, Rc::clone(&cfg_c), Rc::clone(&cb_c));
        });
    }

    let drawer_c = task_drawer.clone();
    let toast_c = Rc::clone(&on_toast);
    let search_c = search_page.clone();
    let installed_c = installed_page.clone();
    let updates_c = updates_page.clone();

    glib::spawn_future_local(async move {
        while let Ok(event) = event_rx.recv().await {
            drawer_c.handle_event(&event);
            if let TaskEvent::Finished {
                label,
                success,
                message,
            } = event
            {
                let summary = if success {
                    format!("{label}: {message}")
                } else {
                    format!("{label} failed: {message}")
                };
                (toast_c)(summary);
                installed_c.reload();
                updates_c.reload();
                search_c.refresh_after_task();
            }
        }
    });

    window.present();
}
