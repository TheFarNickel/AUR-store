use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::backend::aur::AurClient;
use crate::backend::featured::{self, Category};
use crate::backend::pacman;
use crate::backend::runner::TaskRunnerHandle;
use crate::model::{PackageSummary, SourceFilter};
use crate::ui::detail_pane::DetailPane;
use crate::ui::runtime;
use crate::ui::widgets::build_package_row;

#[derive(Clone)]
pub struct SearchPage {
    paned: gtk4::Paned,
    search_entry: gtk4::SearchEntry,
    category_box: gtk4::Box,
    cat_buttons: Rc<Vec<(Category, gtk4::ToggleButton)>>,
    show_inline_categories: Rc<Cell<bool>>,
    list_box: gtk4::ListBox,
    load_more_box: gtk4::Box,
    list_stack: gtk4::Stack,
    scrolled: gtk4::ScrolledWindow,
    detail: DetailPane,
    aur: Arc<AurClient>,
    on_toast: Rc<dyn Fn(String)>,
    filter: Rc<Cell<SourceFilter>>,
    category: Rc<Cell<Category>>,
    results: Rc<RefCell<Vec<PackageSummary>>>,
    seen_names: Rc<RefCell<HashSet<String>>>,
    search_gen: Rc<Cell<u64>>,
    debounce_id: Rc<RefCell<Option<glib::SourceId>>>,
    in_discovery_mode: Rc<Cell<bool>>,
    featured_page: Rc<Cell<usize>>,
    loading_more: Rc<Cell<bool>>,
    has_more: Rc<Cell<bool>>,
}

impl SearchPage {
    pub fn new(
        aur: Arc<AurClient>,
        runner: TaskRunnerHandle,
        on_toast: Rc<dyn Fn(String)>,
        initial_filter: SourceFilter,
        show_inline_categories: bool,
        show_promo: bool,
    ) -> Self {
        let left = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        left.set_margin_top(12);
        left.set_margin_bottom(12);
        left.set_margin_start(12);
        left.set_margin_end(12);
        left.set_width_request(360);

        let search_entry = gtk4::SearchEntry::new();
        search_entry.set_placeholder_text(Some("Search Official & AUR packages..."));

        let filter_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        filter_box.set_homogeneous(true);

        let btn_all = gtk4::ToggleButton::with_label("All");
        btn_all.set_active(initial_filter == SourceFilter::All);
        let btn_official = gtk4::ToggleButton::with_label("Official");
        btn_official.set_group(Some(&btn_all));
        btn_official.set_active(initial_filter == SourceFilter::Official);
        let btn_aur = gtk4::ToggleButton::with_label("AUR");
        btn_aur.set_group(Some(&btn_all));
        btn_aur.set_active(initial_filter == SourceFilter::Aur);

        filter_box.append(&btn_all);
        filter_box.append(&btn_official);
        filter_box.append(&btn_aur);

        let category_box = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        let cat_row1 = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let cat_row2 = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let mut cat_buttons: Vec<(Category, gtk4::ToggleButton)> = Vec::new();
        let mut first_cat_btn: Option<gtk4::ToggleButton> = None;
        for (idx, &cat) in Category::ALL.iter().enumerate() {
            let btn = gtk4::ToggleButton::with_label(cat.label());
            btn.add_css_class("cat-chip");
            btn.set_hexpand(true);
            if let Some(ref first) = first_cat_btn {
                btn.set_group(Some(first));
            } else {
                btn.set_active(true);
                first_cat_btn = Some(btn.clone());
            }
            if idx < 4 {
                cat_row1.append(&btn);
            } else {
                cat_row2.append(&btn);
            }
            cat_buttons.push((cat, btn));
        }
        category_box.append(&cat_row1);
        category_box.append(&cat_row2);
        category_box.set_visible(show_inline_categories);

        let list_box = gtk4::ListBox::new();
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.add_css_class("boxed-list");

        let load_more_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        load_more_box.set_halign(gtk4::Align::Center);
        load_more_box.set_margin_top(10);
        load_more_box.set_margin_bottom(10);
        let more_spinner = gtk4::Spinner::new();
        more_spinner.set_spinning(true);
        let more_label = gtk4::Label::new(Some("Loading more apps..."));
        more_label.add_css_class("dim-label");
        more_label.add_css_class("caption");
        load_more_box.append(&more_spinner);
        load_more_box.append(&more_label);
        load_more_box.set_visible(false);

        let scroll_content = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        scroll_content.append(&list_box);
        scroll_content.append(&load_more_box);

        let scrolled = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .child(&scroll_content)
            .build();

        let no_results = adw::StatusPage::builder()
            .icon_name("edit-find-symbolic")
            .title("No Packages Found")
            .description("Try a different keyword or switch the filter.")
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
        list_stack.add_named(&no_results, Some("empty"));
        list_stack.add_named(&scrolled, Some("results"));
        list_stack.set_visible_child_name("loading");

        left.append(&search_entry);
        left.append(&filter_box);
        left.append(&category_box);
        left.append(&list_stack);

        let detail = DetailPane::new(Arc::clone(&aur), runner, Rc::clone(&on_toast), show_promo);

        let paned = gtk4::Paned::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .position(400)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .start_child(&left)
            .end_child(detail.widget())
            .build();

        let cat_buttons_rc = Rc::new(cat_buttons);
        let page = Self {
            paned,
            search_entry,
            category_box,
            cat_buttons: Rc::clone(&cat_buttons_rc),
            show_inline_categories: Rc::new(Cell::new(show_inline_categories)),
            list_box,
            load_more_box,
            list_stack,
            scrolled,
            detail,
            aur,
            on_toast,
            filter: Rc::new(Cell::new(initial_filter)),
            category: Rc::new(Cell::new(Category::All)),
            results: Rc::new(RefCell::new(Vec::new())),
            seen_names: Rc::new(RefCell::new(HashSet::new())),
            search_gen: Rc::new(Cell::new(0)),
            debounce_id: Rc::new(RefCell::new(None)),
            in_discovery_mode: Rc::new(Cell::new(true)),
            featured_page: Rc::new(Cell::new(0)),
            loading_more: Rc::new(Cell::new(false)),
            has_more: Rc::new(Cell::new(true)),
        };

        page.connect_signals(&btn_all, &btn_official, &btn_aur, &cat_buttons_rc);
        page.reset_featured();
        page
    }

    pub fn widget(&self) -> &gtk4::Paned {
        &self.paned
    }

    pub fn set_inline_categories_visible(&self, visible: bool) {
        self.show_inline_categories.set(visible);
        self.category_box
            .set_visible(visible && self.in_discovery_mode.get());
    }

    pub fn select_category(&self, cat: Category) {
        self.category.set(cat);
        for &(c, ref btn) in self.cat_buttons.iter() {
            if c == cat && !btn.is_active() {
                btn.set_active(true);
            }
        }
        if !self.search_entry.text().trim().is_empty() {
            self.search_entry.set_text("");
        } else {
            self.reset_featured();
        }
    }

    pub fn set_show_promo(&self, show: bool) {
        self.detail.set_show_promo(show);
    }

    pub fn refresh_after_task(&self) {
        self.detail.reload_current();
        self.trigger_search();
    }

    fn connect_signals(
        &self,
        btn_all: &gtk4::ToggleButton,
        btn_official: &gtk4::ToggleButton,
        btn_aur: &gtk4::ToggleButton,
        cat_buttons: &[(Category, gtk4::ToggleButton)],
    ) {
        let p = self.clone();
        self.search_entry.connect_search_changed(move |_| {
            p.schedule_debounced_search();
        });

        let p = self.clone();
        btn_all.connect_toggled(move |b| {
            if b.is_active() {
                p.filter.set(SourceFilter::All);
                p.trigger_search();
            }
        });

        let p = self.clone();
        btn_official.connect_toggled(move |b| {
            if b.is_active() {
                p.filter.set(SourceFilter::Official);
                p.trigger_search();
            }
        });

        let p = self.clone();
        btn_aur.connect_toggled(move |b| {
            if b.is_active() {
                p.filter.set(SourceFilter::Aur);
                p.trigger_search();
            }
        });

        for &(cat, ref btn) in cat_buttons {
            let p = self.clone();
            btn.connect_toggled(move |b| {
                if b.is_active() {
                    p.category.set(cat);
                    if !p.search_entry.text().trim().is_empty() {
                        p.search_entry.set_text("");
                    } else {
                        p.reset_featured();
                    }
                }
            });
        }

        let results = Rc::clone(&self.results);
        let detail = self.detail.clone();
        self.list_box.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let idx = row.index();
                if idx >= 0 {
                    if let Some(summary) = results.borrow().get(idx as usize).cloned() {
                        detail.show_package(summary);
                    }
                }
            }
        });

        let p = self.clone();
        self.scrolled.vadjustment().connect_value_changed(move |adj| {
            if !p.in_discovery_mode.get() || p.loading_more.get() || !p.has_more.get() {
                return;
            }
            let remaining = adj.upper() - (adj.value() + adj.page_size());
            if adj.upper() > adj.page_size() && remaining < 240.0 {
                p.load_next_featured_page();
            }
        });
    }

    fn schedule_debounced_search(&self) {
        if let Some(id) = self.debounce_id.borrow_mut().take() {
            id.remove();
        }
        let p = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
            p.debounce_id.borrow_mut().take();
            p.trigger_search();
        });
        *self.debounce_id.borrow_mut() = Some(id);
    }

    fn reset_featured(&self) {
        let next_gen = self.search_gen.get().wrapping_add(1);
        self.search_gen.set(next_gen);

        self.in_discovery_mode.set(true);
        self.category_box
            .set_visible(self.show_inline_categories.get());
        self.featured_page.set(0);
        self.has_more.set(true);
        self.loading_more.set(false);
        self.load_more_box.set_visible(false);
        self.results.borrow_mut().clear();
        self.seen_names.borrow_mut().clear();
        self.clear_list();
        self.scrolled.vadjustment().set_value(0.0);

        self.list_stack.set_visible_child_name("loading");
        self.load_next_featured_page();
    }

    fn load_next_featured_page(&self) {
        if self.loading_more.get() || !self.has_more.get() {
            return;
        }
        let page_idx = self.featured_page.get();
        let gen = self.search_gen.get();
        let filter = self.filter.get();
        let category = self.category.get();
        let seen_snapshot = self.seen_names.borrow().clone();

        self.loading_more.set(true);
        if page_idx > 0 {
            self.load_more_box.set_visible(true);
        }

        let aur = Arc::clone(&self.aur);
        let (tx, rx) = async_channel::bounded(1);
        runtime().spawn(async move {
            let res =
                featured::load_featured_page(&aur, filter, category, page_idx, &seen_snapshot)
                    .await;
            let _ = tx.send(res).await;
        });

        let page = self.clone();
        glib::spawn_future_local(async move {
            if let Ok((pkgs, warning, more)) = rx.recv().await {
                if page.search_gen.get() != gen {
                    return;
                }
                page.loading_more.set(false);
                page.load_more_box.set_visible(false);
                page.featured_page.set(page_idx + 1);
                page.has_more.set(more);

                if let Some(msg) = warning {
                    (page.on_toast)(msg);
                }

                if pkgs.is_empty() && page.results.borrow().is_empty() {
                    if more {
                        page.load_next_featured_page();
                    } else {
                        page.list_stack.set_visible_child_name("empty");
                    }
                    return;
                }

                page.append_list(pkgs);
                page.list_stack.set_visible_child_name("results");
            }
        });
    }

    fn trigger_search(&self) {
        let query = self.search_entry.text().trim().to_string();
        if query.is_empty() {
            self.reset_featured();
            return;
        }

        self.in_discovery_mode.set(false);
        self.category_box.set_visible(false);
        self.loading_more.set(false);
        self.load_more_box.set_visible(false);

        let next_gen = self.search_gen.get().wrapping_add(1);
        self.search_gen.set(next_gen);

        let filter = self.filter.get();
        self.list_stack.set_visible_child_name("loading");

        let aur = Arc::clone(&self.aur);
        let (tx, rx) = async_channel::bounded(1);

        runtime().spawn(async move {
            let installed_map = pacman::installed_versions_map().await.unwrap_or_default();

            let (official_res, aur_res) = tokio::join!(
                async {
                    if matches!(filter, SourceFilter::All | SourceFilter::Official) {
                        pacman::search_official(&query).await
                    } else {
                        Ok(Vec::new())
                    }
                },
                async {
                    if matches!(filter, SourceFilter::All | SourceFilter::Aur) {
                        aur.search_aur(&query, &installed_map).await
                    } else {
                        Ok(Vec::new())
                    }
                }
            );

            let mut combined = Vec::new();
            let mut warning: Option<String> = None;

            match official_res {
                Ok(pkgs) => combined.extend(pkgs.into_iter().take(150)),
                Err(e) => warning = Some(format!("Official search error: {e}")),
            }

            match aur_res {
                Ok(pkgs) => combined.extend(pkgs.into_iter().take(150)),
                Err(e) => {
                    let msg = format!("AUR unavailable: {e}");
                    warning = Some(match warning {
                        Some(prev) => format!("{prev}; {msg}"),
                        None => msg,
                    });
                }
            }

            let _ = tx.send((combined, warning)).await;
        });

        let page = self.clone();
        glib::spawn_future_local(async move {
            if let Ok((pkgs, warning)) = rx.recv().await {
                if page.search_gen.get() != next_gen {
                    return;
                }
                if let Some(msg) = warning {
                    (page.on_toast)(msg);
                }
                page.populate_list(pkgs);
            }
        });
    }

    fn clear_list(&self) {
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }
    }

    fn append_list(&self, pkgs: Vec<PackageSummary>) {
        let mut seen = self.seen_names.borrow_mut();
        let mut results = self.results.borrow_mut();
        for pkg in pkgs {
            if seen.insert(pkg.name.clone()) {
                self.list_box.append(&build_package_row(&pkg));
                results.push(pkg);
            }
        }
    }

    fn populate_list(&self, pkgs: Vec<PackageSummary>) {
        self.clear_list();
        self.seen_names.borrow_mut().clear();
        if pkgs.is_empty() {
            self.results.borrow_mut().clear();
            self.list_stack.set_visible_child_name("empty");
            return;
        }

        for pkg in &pkgs {
            self.list_box.append(&build_package_row(pkg));
        }
        *self.results.borrow_mut() = pkgs;
        self.list_stack.set_visible_child_name("results");
    }
}
