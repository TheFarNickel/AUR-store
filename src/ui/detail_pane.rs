use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::backend::aur::AurClient;
use crate::backend::pacman;
use crate::backend::runner::TaskRunnerHandle;
use crate::model::{PackageDetail, PackageSummary, TaskKind};
use crate::ui::icons::build_package_icon;
use crate::ui::runtime;

const FLATSTORE_URL: &str = "https://github.com/whilnew/flatstore";
const FLATSTORE_ICON_BYTES: &[u8] = include_bytes!("../../assets/flatstore-icon.png");

#[derive(Clone)]
pub struct DetailPane {
    stack: gtk4::Stack,
    content_box: gtk4::Box,
    empty_promo: adw::Clamp,
    aur: Arc<AurClient>,
    runner: TaskRunnerHandle,
    on_toast: Rc<dyn Fn(String)>,
    load_gen: Rc<Cell<u64>>,
    show_promo: Rc<Cell<bool>>,
    current_summary: Rc<RefCell<Option<PackageSummary>>>,
}

impl DetailPane {
    pub fn new(
        aur: Arc<AurClient>,
        runner: TaskRunnerHandle,
        on_toast: Rc<dyn Fn(String)>,
        show_promo: bool,
    ) -> Self {
        let stack = gtk4::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        let empty_promo = build_flatstore_promo();
        empty_promo.set_visible(show_promo);
        let empty = adw::StatusPage::builder()
            .icon_name("system-software-install-symbolic")
            .title("Select a Package")
            .description("Choose a package from the list to inspect metadata, dependencies, or its PKGBUILD.")
            .child(&empty_promo)
            .build();
        stack.add_named(&empty, Some("empty"));

        let spinner = gtk4::Spinner::new();
        spinner.set_spinning(true);
        spinner.set_halign(gtk4::Align::Center);
        spinner.set_valign(gtk4::Align::Center);
        spinner.set_width_request(32);
        spinner.set_height_request(32);
        stack.add_named(&spinner, Some("loading"));

        let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
        content_box.set_margin_top(20);
        content_box.set_margin_bottom(20);
        content_box.set_margin_start(24);
        content_box.set_margin_end(24);

        let scrolled = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&content_box)
            .build();
        stack.add_named(&scrolled, Some("detail"));
        stack.set_visible_child_name("empty");

        Self {
            stack,
            content_box,
            empty_promo,
            aur,
            runner,
            on_toast,
            load_gen: Rc::new(Cell::new(0)),
            show_promo: Rc::new(Cell::new(show_promo)),
            current_summary: Rc::new(RefCell::new(None)),
        }
    }

    pub fn set_show_promo(&self, show: bool) {
        self.show_promo.set(show);
        self.empty_promo.set_visible(show);
        if self.stack.visible_child_name().as_deref() == Some("detail") {
            self.reload_current();
        }
    }

    pub fn widget(&self) -> &gtk4::Stack {
        &self.stack
    }

    pub fn reload_current(&self) {
        if let Some(summary) = self.current_summary.borrow().clone() {
            self.show_package(summary);
        }
    }

    pub fn show_package(&self, summary: PackageSummary) {
        *self.current_summary.borrow_mut() = Some(summary.clone());
        let next_gen = self.load_gen.get().wrapping_add(1);
        self.load_gen.set(next_gen);
        self.stack.set_visible_child_name("loading");

        let pane = self.clone();
        let aur = Arc::clone(&self.aur);

        let (tx, rx) = async_channel::bounded(1);
        runtime().spawn(async move {
            let installed_map = pacman::installed_versions_map().await.unwrap_or_default();
            let is_installed = installed_map.contains_key(&summary.name);
            let result = if summary.source.is_aur() {
                match aur.get_aur_detail(&summary.name, &installed_map).await {
                    Ok(detail) => Ok(detail),
                    Err(err) if is_installed => {
                        pacman::get_official_detail(&summary.name, true)
                            .await
                            .map(|mut d| {
                                d.summary.source = crate::model::PackageSource::Aur;
                                d
                            })
                            .or(Err(err))
                    }
                    Err(err) => Err(err),
                }
            } else {
                pacman::get_official_detail(&summary.name, is_installed).await
            };
            let _ = tx.send(result).await;
        });

        glib::spawn_future_local(async move {
            if let Ok(result) = rx.recv().await {
                if pane.load_gen.get() != next_gen {
                    return;
                }
                match result {
                    Ok(detail) => {
                        pane.render_detail(detail);
                        pane.stack.set_visible_child_name("detail");
                    }
                    Err(err) => {
                        (pane.on_toast)(format!("Failed to load package details: {err}"));
                        pane.stack.set_visible_child_name("empty");
                    }
                }
            }
        });
    }

    fn render_detail(&self, detail: PackageDetail) {
        while let Some(child) = self.content_box.first_child() {
            self.content_box.remove(&child);
        }

        if detail.summary.out_of_date.is_some() {
            let banner = adw::Banner::new("This AUR package has been flagged out-of-date.");
            banner.set_revealed(true);
            self.content_box.append(&banner);
        }

        let header = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
        header.set_valign(gtk4::Align::Center);
        header.add_css_class("detail-hero-card");

        let icon_widget = build_package_icon(&detail.summary, 56);

        let title_col = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        title_col.set_hexpand(true);

        let title = gtk4::Label::new(Some(&detail.summary.name));
        title.add_css_class("title-1");
        title.set_xalign(0.0);
        title.set_selectable(true);

        let meta_pills = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let source_pill = gtk4::Label::new(Some(detail.summary.source.label()));
        source_pill.add_css_class("pill");
        if detail.summary.source.is_aur() {
            source_pill.add_css_class("pill-aur");
        } else {
            source_pill.add_css_class("pill-official");
        }
        let ver_lbl = gtk4::Label::new(Some(&detail.summary.version));
        ver_lbl.add_css_class("dim-label");
        meta_pills.append(&source_pill);
        meta_pills.append(&ver_lbl);

        if detail.summary.installed {
            let inst_pill = gtk4::Label::new(Some("Installed"));
            inst_pill.add_css_class("pill");
            inst_pill.add_css_class("pill-installed");
            meta_pills.append(&inst_pill);
        }

        title_col.append(&title);
        title_col.append(&meta_pills);

        let actions_col = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        actions_col.set_valign(gtk4::Align::Center);

        if detail.summary.installed {
            let has_update = detail
                .summary
                .installed_version
                .as_deref()
                .map(|iv| iv != detail.summary.version.as_str())
                .unwrap_or(false);

            if has_update {
                let upd_btn = gtk4::Button::with_label("Update");
                upd_btn.add_css_class("suggested-action");
                upd_btn.set_width_request(136);
                let runner = self.runner.clone();
                let name = detail.summary.name.clone();
                let source = detail.summary.source.clone();
                upd_btn.connect_clicked(move |_| {
                    runner.enqueue(TaskKind::UpdatePackage {
                        name: name.clone(),
                        source: source.clone(),
                    });
                });
                actions_col.append(&upd_btn);
            }

            let rm_btn = gtk4::Button::with_label("Remove");
            rm_btn.add_css_class("destructive-action");
            rm_btn.set_width_request(136);
            let runner = self.runner.clone();
            let name = detail.summary.name.clone();
            rm_btn.connect_clicked(move |_| {
                runner.enqueue(TaskKind::Remove { name: name.clone() });
            });
            actions_col.append(&rm_btn);
        } else {
            let btn = gtk4::Button::with_label("Install");
            btn.add_css_class("suggested-action");
            btn.set_width_request(136);
            let runner = self.runner.clone();
            let name = detail.summary.name.clone();
            let source = detail.summary.source.clone();
            btn.connect_clicked(move |_| {
                runner.enqueue(TaskKind::Install {
                    name: name.clone(),
                    source: source.clone(),
                });
            });
            actions_col.append(&btn);
        }

        let pkgbuild_revealer = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideDown)
            .reveal_child(false)
            .build();

        if detail.summary.source.is_aur() {
            let pkgbuild_btn = gtk4::Button::with_label("View PKGBUILD");
            pkgbuild_btn.set_width_request(136);
            actions_col.append(&pkgbuild_btn);

            let pkg_buffer = gtk4::TextBuffer::new(None);
            let pkg_view = gtk4::TextView::with_buffer(&pkg_buffer);
            pkg_view.set_editable(false);
            pkg_view.set_monospace(true);
            pkg_view.add_css_class("monospace-view");
            pkg_view.add_css_class("task-log-surface");

            let pkg_scroll = gtk4::ScrolledWindow::builder()
                .min_content_height(240)
                .max_content_height(420)
                .child(&pkg_view)
                .build();

            let pkg_frame = gtk4::Frame::builder().child(&pkg_scroll).build();
            pkgbuild_revealer.set_child(Some(&pkg_frame));

            let loaded = Rc::new(Cell::new(false));
            let aur = Arc::clone(&self.aur);
            let on_toast = Rc::clone(&self.on_toast);
            let pkg_base = detail
                .package_base
                .clone()
                .unwrap_or_else(|| detail.summary.name.clone());
            let rev = pkgbuild_revealer.clone();

            pkgbuild_btn.connect_clicked(move |btn| {
                let will_show = !rev.reveals_child();
                rev.set_reveal_child(will_show);
                btn.set_label(if will_show {
                    "Hide PKGBUILD"
                } else {
                    "View PKGBUILD"
                });

                if will_show && !loaded.get() {
                    loaded.set(true);
                    pkg_buffer.set_text("Loading PKGBUILD...");
                    let aur_c = Arc::clone(&aur);
                    let base_c = pkg_base.clone();
                    let buf_c = pkg_buffer.clone();
                    let toast_c = Rc::clone(&on_toast);
                    let loaded_c = Rc::clone(&loaded);
                    let (tx, rx) = async_channel::bounded(1);
                    runtime().spawn(async move {
                        let res = aur_c.fetch_pkgbuild(&base_c).await;
                        let _ = tx.send(res).await;
                    });
                    glib::spawn_future_local(async move {
                        if let Ok(res) = rx.recv().await {
                            match res {
                                Ok(text) => buf_c.set_text(&text),
                                Err(err) => {
                                    loaded_c.set(false);
                                    buf_c.set_text(&format!("Failed to load PKGBUILD: {err}"));
                                    (toast_c)(format!("Failed to fetch PKGBUILD: {err}"));
                                }
                            }
                        }
                    });
                }
            });
        }

        header.append(&icon_widget);
        header.append(&title_col);
        header.append(&actions_col);
        self.content_box.append(&header);

        if !detail.summary.description.is_empty() {
            let desc = gtk4::Label::new(Some(&detail.summary.description));
            desc.set_xalign(0.0);
            desc.set_wrap(true);
            desc.set_selectable(true);
            self.content_box.append(&desc);
        }

        let meta_group = adw::PreferencesGroup::new();
        if let Some(ref m) = detail.maintainer {
            add_meta_row(&meta_group, "Maintainer", m);
        }
        if !detail.licenses.is_empty() {
            add_meta_row(&meta_group, "License", &detail.licenses.join(", "));
        }
        if let Some(ref url) = detail.url {
            add_url_row(&meta_group, "Upstream URL", url);
        }
        if let Some(votes) = detail.summary.votes {
            add_meta_row(&meta_group, "Votes", &votes.to_string());
        }
        if let Some(pop) = detail.summary.popularity {
            add_meta_row(&meta_group, "Popularity", &format!("{pop:.2}"));
        }
        if let Some(ref dl) = detail.download_size {
            add_meta_row(&meta_group, "Download Size", dl);
        }
        if let Some(ref inst) = detail.installed_size {
            add_meta_row(&meta_group, "Installed Size", inst);
        }
        if !detail.depends.is_empty() {
            add_meta_row(&meta_group, "Dependencies", &detail.depends.join(", "));
        }
        if !detail.make_depends.is_empty() {
            add_meta_row(
                &meta_group,
                "Make Dependencies",
                &detail.make_depends.join(", "),
            );
        }
        if !detail.opt_depends.is_empty() {
            add_meta_row(
                &meta_group,
                "Optional Dependencies",
                &detail.opt_depends.join("\n"),
            );
        }

        self.content_box.append(&meta_group);

        if detail.summary.source.is_aur() {
            self.content_box.append(&pkgbuild_revealer);
        }

        if self.show_promo.get() {
            self.content_box.append(&build_flatstore_promo());
        }
    }
}

fn add_meta_row(group: &adw::PreferencesGroup, title: &str, value: &str) {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    row.set_subtitle(value);
    row.set_subtitle_selectable(true);
    row.add_css_class("property");
    group.add(&row);
}

fn add_url_row(group: &adw::PreferencesGroup, title: &str, url: &str) {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    row.set_subtitle(url);
    row.set_subtitle_selectable(true);
    row.set_activatable(true);
    row.add_css_class("property");

    let open_btn = gtk4::Button::from_icon_name("external-link-symbolic");
    open_btn.add_css_class("flat");
    open_btn.set_valign(gtk4::Align::Center);
    open_btn.set_tooltip_text(Some("Open in browser"));

    let uri = url.to_string();
    open_btn.connect_clicked(move |btn| {
        let win = btn.root().and_downcast::<gtk4::Window>();
        gtk4::UriLauncher::new(&uri).launch(win.as_ref(), gtk4::gio::Cancellable::NONE, |_| {});
    });

    let uri_row = url.to_string();
    row.connect_activated(move |r| {
        let win = r.root().and_downcast::<gtk4::Window>();
        gtk4::UriLauncher::new(&uri_row).launch(win.as_ref(), gtk4::gio::Cancellable::NONE, |_| {});
    });

    row.add_suffix(&open_btn);
    group.add(&row);
}

fn build_flatstore_promo() -> adw::Clamp {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    row.set_valign(gtk4::Align::Center);

    let icon_widget: gtk4::Widget =
        match gtk4::gdk::Texture::from_bytes(&glib::Bytes::from_static(FLATSTORE_ICON_BYTES)) {
            Ok(tex) => {
                let img = gtk4::Image::from_paintable(Some(&tex));
                img.set_pixel_size(40);
                img.set_valign(gtk4::Align::Center);
                img.upcast()
            }
            Err(_) => {
                let img = gtk4::Image::from_icon_name("system-software-install-symbolic");
                img.set_pixel_size(36);
                img.upcast()
            }
        };

    let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_col.set_hexpand(true);

    let title = gtk4::Label::new(Some("Enjoy this store? Consider installing Flatstore too!"));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_wrap(true);

    let subtitle = gtk4::Label::new(Some("Lightweight Flatpak store for Linux • github.com/whilnew/flatstore"));
    subtitle.add_css_class("dim-label");
    subtitle.add_css_class("caption");
    subtitle.set_xalign(0.0);
    subtitle.set_wrap(true);

    text_col.append(&title);
    text_col.append(&subtitle);

    let ext_icon = gtk4::Image::from_icon_name("external-link-symbolic");
    ext_icon.add_css_class("dim-label");
    ext_icon.set_valign(gtk4::Align::Center);

    row.append(&icon_widget);
    row.append(&text_col);
    row.append(&ext_icon);

    let btn = gtk4::Button::builder().child(&row).build();
    btn.add_css_class("promo-card");
    btn.set_tooltip_text(Some(FLATSTORE_URL));
    btn.connect_clicked(|b| {
        let win = b.root().and_downcast::<gtk4::Window>();
        gtk4::UriLauncher::new(FLATSTORE_URL).launch(
            win.as_ref(),
            gtk4::gio::Cancellable::NONE,
            |_| {},
        );
    });

    adw::Clamp::builder()
        .maximum_size(440)
        .margin_top(24)
        .child(&btn)
        .build()
}
