use gtk4::prelude::*;

use crate::model::PackageSummary;
use crate::ui::icons::build_package_icon;

pub fn build_package_row(pkg: &PackageSummary) -> gtk4::ListBoxRow {
    let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    row_box.add_css_class("pkg-row");
    row_box.set_valign(gtk4::Align::Center);

    let icon = build_package_icon(pkg, 36);
    row_box.append(&icon);

    let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    outer.set_hexpand(true);

    let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);

    let name_lbl = gtk4::Label::new(Some(&pkg.name));
    name_lbl.add_css_class("heading");
    name_lbl.set_xalign(0.0);
    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let source_pill = gtk4::Label::new(Some(pkg.source.label()));
    source_pill.add_css_class("pill");
    if pkg.source.is_aur() {
        source_pill.add_css_class("pill-aur");
    } else {
        source_pill.add_css_class("pill-official");
    }

    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let ver_lbl = gtk4::Label::new(Some(&pkg.version));
    ver_lbl.add_css_class("dim-label");
    ver_lbl.add_css_class("caption");

    top.append(&name_lbl);
    top.append(&source_pill);
    top.append(&spacer);
    top.append(&ver_lbl);

    let desc_lbl = gtk4::Label::new(Some(if pkg.description.is_empty() {
        "No description"
    } else {
        &pkg.description
    }));
    desc_lbl.add_css_class("dim-label");
    desc_lbl.set_xalign(0.0);
    desc_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    desc_lbl.set_lines(1);

    outer.append(&top);
    outer.append(&desc_lbl);

    let bottom = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let mut has_bottom = false;

    if let Some(votes) = pkg.votes {
        let votes_lbl = gtk4::Label::new(Some(&format!("★ {votes}")));
        votes_lbl.add_css_class("dim-label");
        votes_lbl.add_css_class("caption");
        bottom.append(&votes_lbl);
        has_bottom = true;
    }

    if pkg.out_of_date.is_some() {
        let ood = gtk4::Label::new(Some("Out of date"));
        ood.add_css_class("pill");
        ood.add_css_class("pill-outdated");
        bottom.append(&ood);
        has_bottom = true;
    }

    if pkg.installed {
        let b_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        b_spacer.set_hexpand(true);
        bottom.append(&b_spacer);

        let inst_pill = gtk4::Label::new(Some("Installed"));
        inst_pill.add_css_class("pill");
        inst_pill.add_css_class("pill-installed");
        bottom.append(&inst_pill);
        has_bottom = true;
    }

    if has_bottom {
        outer.append(&bottom);
    }

    row_box.append(&outer);
    gtk4::ListBoxRow::builder().child(&row_box).build()
}
