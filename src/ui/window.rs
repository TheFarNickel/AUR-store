use std::rc::Rc;
use std::sync::Arc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::backend::aur::AurClient;
use crate::backend::runner::TaskRunnerHandle;
use crate::model::TaskEvent;
use crate::ui::installed_page::InstalledPage;
use crate::ui::runtime;
use crate::ui::search_page::SearchPage;
use crate::ui::task_drawer::TaskDrawer;
use crate::ui::updates_page::UpdatesPage;

pub fn build_window(app: &adw::Application) {
    let aur = Arc::new(AurClient::new().expect("failed to initialize AUR HTTP client"));
    let (runner, event_rx) = TaskRunnerHandle::spawn(runtime().handle());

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

    let search_page = SearchPage::new(Arc::clone(&aur), runner.clone(), Rc::clone(&on_toast));
    let installed_page = InstalledPage::new(Arc::clone(&aur), runner.clone(), Rc::clone(&on_toast));

    let search_stack_page =
        view_stack.add_titled_with_icon(search_page.widget(), Some("search"), "Search", "system-search-symbolic");
    let _ = search_stack_page;

    let _installed_stack_page = view_stack.add_titled_with_icon(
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

    let updates_stack_page_clone = updates_stack_page.clone();
    let on_badge: Rc<dyn Fn(u32)> = Rc::new(move |count| {
        updates_stack_page_clone.set_badge_number(count);
        updates_stack_page_clone.set_needs_attention(count > 0);
    });

    let updates_page = UpdatesPage::new(
        Arc::clone(&aur),
        runner.clone(),
        Rc::clone(&on_toast),
        on_badge,
    );
    updates_placeholder.append(updates_page.widget());

    let switcher = adw::ViewSwitcher::builder()
        .stack(&view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&switcher));

    let task_drawer = TaskDrawer::new(runner);

    let main_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    main_box.append(&view_stack);
    main_box.append(task_drawer.widget());

    toast_overlay.set_child(Some(&main_box));

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&toast_overlay));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("AUR Store")
        .icon_name("aur-store")
        .default_width(1120)
        .default_height(740)
        .content(&toolbar_view)
        .build();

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
