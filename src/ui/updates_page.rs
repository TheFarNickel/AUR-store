use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::backend::aur::AurClient;
use crate::backend::pacman;
use crate::backend::runner::TaskRunnerHandle;
use crate::model::{TaskKind, UpdateItem};
use crate::ui::runtime;

#[derive(Clone)]
pub struct UpdatesPage {
    root: gtk4::Box,
    stack: gtk4::Stack,
    list_box: gtk4::ListBox,
    update_all_btn: gtk4::Button,
    check_btn: gtk4::Button,
    aur: Arc<AurClient>,
    runner: TaskRunnerHandle,
    on_toast: Rc<dyn Fn(String)>,
    on_badge: Rc<dyn Fn(u32)>,
    check_gen: Rc<Cell<u64>>,
}

impl UpdatesPage {
    pub fn new(
        aur: Arc<AurClient>,
        runner: TaskRunnerHandle,
        on_toast: Rc<dyn Fn(String)>,
        on_badge: Rc<dyn Fn(u32)>,
    ) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        root.set_margin_top(16);
        root.set_margin_bottom(16);
        root.set_margin_start(24);
        root.set_margin_end(24);

        let top_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let heading = gtk4::Label::new(Some("Available Updates"));
        heading.add_css_class("title-2");
        heading.set_xalign(0.0);
        heading.set_hexpand(true);

        let check_btn = gtk4::Button::with_label("Check for Updates");
        let update_all_btn = gtk4::Button::with_label("Update All");
        update_all_btn.add_css_class("suggested-action");
        update_all_btn.set_sensitive(false);

        top_bar.append(&heading);
        top_bar.append(&check_btn);
        top_bar.append(&update_all_btn);

        let list_box = gtk4::ListBox::new();
        list_box.set_selection_mode(gtk4::SelectionMode::None);
        list_box.add_css_class("boxed-list");

        let clamp = adw::Clamp::builder()
            .maximum_size(860)
            .child(&list_box)
            .build();

        let scrolled = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .child(&clamp)
            .build();

        let up_to_date = adw::StatusPage::builder()
            .icon_name("emblem-ok-symbolic")
            .title("System is Up to Date")
            .description("All Official and AUR packages are at their latest versions.")
            .build();

        let spinner = gtk4::Spinner::new();
        spinner.set_spinning(true);
        spinner.set_halign(gtk4::Align::Center);
        spinner.set_valign(gtk4::Align::Center);
        spinner.set_width_request(32);
        spinner.set_height_request(32);

        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&spinner, Some("loading"));
        stack.add_named(&up_to_date, Some("empty"));
        stack.add_named(&scrolled, Some("list"));
        stack.set_visible_child_name("loading");

        root.append(&top_bar);
        root.append(&stack);

        let page = Self {
            root,
            stack,
            list_box,
            update_all_btn,
            check_btn,
            aur,
            runner,
            on_toast,
            on_badge,
            check_gen: Rc::new(Cell::new(0)),
        };

        let p = page.clone();
        page.check_btn.connect_clicked(move |_| {
            p.reload();
        });

        let runner_c = page.runner.clone();
        page.update_all_btn.connect_clicked(move |_| {
            runner_c.enqueue(TaskKind::UpdateAll);
        });

        page.reload();
        page
    }

    pub fn widget(&self) -> &gtk4::Box {
        &self.root
    }

    pub fn reload(&self) {
        let next_gen = self.check_gen.get().wrapping_add(1);
        self.check_gen.set(next_gen);
        self.stack.set_visible_child_name("loading");
        self.check_btn.set_sensitive(false);
        self.update_all_btn.set_sensitive(false);

        let aur = Arc::clone(&self.aur);
        let (tx, rx) = async_channel::bounded(1);

        runtime().spawn(async move {
            let (official_res, foreign_res) =
                tokio::join!(pacman::check_official_updates(), pacman::list_foreign_versions());

            let mut updates = Vec::new();
            let mut warning: Option<String> = None;

            match official_res {
                Ok(items) => updates.extend(items),
                Err(e) => warning = Some(format!("Official update check failed: {e}")),
            }

            if let Ok(foreign) = foreign_res {
                match aur.check_aur_updates(&foreign).await {
                    Ok(items) => updates.extend(items),
                    Err(e) => {
                        let msg = format!("AUR update check failed: {e}");
                        warning = Some(match warning {
                            Some(prev) => format!("{prev}; {msg}"),
                            None => msg,
                        });
                    }
                }
            }

            updates.sort_by(|a, b| a.name.cmp(&b.name));
            let _ = tx.send((updates, warning)).await;
        });

        let page = self.clone();
        glib::spawn_future_local(async move {
            if let Ok((updates, warning)) = rx.recv().await {
                if page.check_gen.get() != next_gen {
                    return;
                }
                page.check_btn.set_sensitive(true);
                if let Some(msg) = warning {
                    (page.on_toast)(msg);
                }
                page.populate(updates);
            }
        });
    }

    fn populate(&self, updates: Vec<UpdateItem>) {
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        let count = updates.len() as u32;
        (self.on_badge)(count);
        self.update_all_btn.set_sensitive(count > 0);

        if updates.is_empty() {
            self.stack.set_visible_child_name("empty");
            return;
        }

        for item in updates {
            let row = adw::ActionRow::new();
            row.set_use_markup(false);
            row.set_title(&item.name);
            row.set_subtitle(&format!("{} → {}", item.old_version, item.new_version));

            let pill = gtk4::Label::new(Some(item.source.label()));
            pill.add_css_class("pill");
            pill.set_valign(gtk4::Align::Center);
            if item.source.is_aur() {
                pill.add_css_class("pill-aur");
            } else {
                pill.add_css_class("pill-official");
            }

            let btn = gtk4::Button::with_label("Update");
            btn.set_valign(gtk4::Align::Center);
            let runner = self.runner.clone();
            let name = item.name.clone();
            let source = item.source.clone();
            btn.connect_clicked(move |_| {
                runner.enqueue(TaskKind::UpdatePackage {
                    name: name.clone(),
                    source: source.clone(),
                });
            });

            row.add_suffix(&pill);
            row.add_suffix(&btn);
            self.list_box.append(&row);
        }

        self.stack.set_visible_child_name("list");
    }
}
