use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::backend::aur::AurClient;
use crate::backend::pacman;
use crate::backend::runner::TaskRunnerHandle;
use crate::model::{InstalledFilter, PackageSummary};
use crate::ui::detail_pane::DetailPane;
use crate::ui::runtime;
use crate::ui::widgets::build_package_row;

#[derive(Clone)]
pub struct InstalledPage {
    paned: gtk4::Paned,
    filter_entry: gtk4::SearchEntry,
    list_box: gtk4::ListBox,
    list_stack: gtk4::Stack,
    count_label: gtk4::Label,
    detail: DetailPane,
    on_toast: Rc<dyn Fn(String)>,
    filter: Rc<Cell<InstalledFilter>>,
    all_items: Rc<RefCell<Vec<PackageSummary>>>,
    visible_items: Rc<RefCell<Vec<PackageSummary>>>,
    load_gen: Rc<Cell<u64>>,
}

impl InstalledPage {
    pub fn new(
        aur: Arc<AurClient>,
        runner: TaskRunnerHandle,
        on_toast: Rc<dyn Fn(String)>,
        show_promo: bool,
    ) -> Self {
        let left = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        left.set_margin_top(12);
        left.set_margin_bottom(12);
        left.set_margin_start(12);
        left.set_margin_end(12);
        left.set_width_request(360);

        let filter_entry = gtk4::SearchEntry::new();
        filter_entry.set_placeholder_text(Some("Filter installed packages..."));

        let filter_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        filter_box.set_homogeneous(true);

        let btn_all = gtk4::ToggleButton::with_label("All");
        btn_all.set_active(true);
        let btn_explicit = gtk4::ToggleButton::with_label("Explicit");
        btn_explicit.set_group(Some(&btn_all));
        let btn_aur = gtk4::ToggleButton::with_label("AUR");
        btn_aur.set_group(Some(&btn_all));

        filter_box.append(&btn_all);
        filter_box.append(&btn_explicit);
        filter_box.append(&btn_aur);

        let count_label = gtk4::Label::new(Some("Loading installed packages..."));
        count_label.add_css_class("dim-label");
        count_label.add_css_class("caption");
        count_label.set_xalign(0.0);

        let list_box = gtk4::ListBox::new();
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.add_css_class("boxed-list");

        let scrolled = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .child(&list_box)
            .build();

        let empty = adw::StatusPage::builder()
            .icon_name("package-x-generic-symbolic")
            .title("No Matching Packages")
            .build();

        let spinner = gtk4::Spinner::new();
        spinner.set_spinning(true);
        spinner.set_halign(gtk4::Align::Center);
        spinner.set_valign(gtk4::Align::Center);
        spinner.set_width_request(28);
        spinner.set_height_request(28);

        let list_stack = gtk4::Stack::new();
        list_stack.set_vexpand(true);
        list_stack.add_named(&spinner, Some("loading"));
        list_stack.add_named(&empty, Some("empty"));
        list_stack.add_named(&scrolled, Some("results"));
        list_stack.set_visible_child_name("loading");

        left.append(&filter_entry);
        left.append(&filter_box);
        left.append(&count_label);
        left.append(&list_stack);

        let detail = DetailPane::new(aur, runner, Rc::clone(&on_toast), show_promo);

        let paned = gtk4::Paned::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .position(400)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .start_child(&left)
            .end_child(detail.widget())
            .build();

        let page = Self {
            paned,
            filter_entry,
            list_box,
            list_stack,
            count_label,
            detail,
            on_toast,
            filter: Rc::new(Cell::new(InstalledFilter::All)),
            all_items: Rc::new(RefCell::new(Vec::new())),
            visible_items: Rc::new(RefCell::new(Vec::new())),
            load_gen: Rc::new(Cell::new(0)),
        };

        page.connect_signals(&btn_all, &btn_explicit, &btn_aur);
        page.reload();
        page
    }

    pub fn widget(&self) -> &gtk4::Paned {
        &self.paned
    }

    pub fn set_show_promo(&self, show: bool) {
        self.detail.set_show_promo(show);
    }

    pub fn reload(&self) {
        self.detail.reload_current();
        let filter = self.filter.get();
        let next_gen = self.load_gen.get().wrapping_add(1);
        self.load_gen.set(next_gen);
        self.list_stack.set_visible_child_name("loading");

        let (tx, rx) = async_channel::bounded(1);
        runtime().spawn(async move {
            let res = pacman::list_installed(filter).await;
            let _ = tx.send(res).await;
        });

        let page = self.clone();
        glib::spawn_future_local(async move {
            if let Ok(res) = rx.recv().await {
                if page.load_gen.get() != next_gen {
                    return;
                }
                match res {
                    Ok(pkgs) => {
                        *page.all_items.borrow_mut() = pkgs;
                        page.apply_text_filter();
                    }
                    Err(err) => {
                        (page.on_toast)(format!("Failed to list installed packages: {err}"));
                        page.list_stack.set_visible_child_name("empty");
                    }
                }
            }
        });
    }

    fn connect_signals(
        &self,
        btn_all: &gtk4::ToggleButton,
        btn_explicit: &gtk4::ToggleButton,
        btn_aur: &gtk4::ToggleButton,
    ) {
        let p = self.clone();
        self.filter_entry.connect_search_changed(move |_| {
            p.apply_text_filter();
        });

        let p = self.clone();
        btn_all.connect_toggled(move |b| {
            if b.is_active() {
                p.filter.set(InstalledFilter::All);
                p.reload();
            }
        });

        let p = self.clone();
        btn_explicit.connect_toggled(move |b| {
            if b.is_active() {
                p.filter.set(InstalledFilter::Explicit);
                p.reload();
            }
        });

        let p = self.clone();
        btn_aur.connect_toggled(move |b| {
            if b.is_active() {
                p.filter.set(InstalledFilter::Foreign);
                p.reload();
            }
        });

        let visible = Rc::clone(&self.visible_items);
        let detail = self.detail.clone();
        self.list_box.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let idx = row.index();
                if idx >= 0 {
                    if let Some(summary) = visible.borrow().get(idx as usize).cloned() {
                        detail.show_package(summary);
                    }
                }
            }
        });
    }

    fn apply_text_filter(&self) {
        let needle = self.filter_entry.text().trim().to_lowercase();
        let filtered: Vec<PackageSummary> = self
            .all_items
            .borrow()
            .iter()
            .filter(|p| {
                needle.is_empty()
                    || p.name.to_lowercase().contains(&needle)
                    || p.description.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();

        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        self.count_label
            .set_text(&format!("{} packages", filtered.len()));

        if filtered.is_empty() {
            self.visible_items.borrow_mut().clear();
            self.list_stack.set_visible_child_name("empty");
            return;
        }

        for pkg in &filtered {
            self.list_box.append(&build_package_row(pkg));
        }
        *self.visible_items.borrow_mut() = filtered;
        self.list_stack.set_visible_child_name("results");
    }
}
