use gtk4::glib;
use gtk4::prelude::*;

use crate::backend::icons::{cached_icon_path, fetch_remote_icon, icon_candidates};
use crate::model::PackageSummary;
use crate::ui::runtime;

pub fn resolve_icon_name(pkg_name: &str) -> Option<String> {
    let display = gtk4::gdk::Display::default()?;
    let theme = gtk4::IconTheme::for_display(&display);
    for candidate in icon_candidates(pkg_name) {
        if theme.has_icon(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn build_package_icon(pkg: &PackageSummary, size: i32) -> gtk4::Widget {
    if let Some(icon_name) = resolve_icon_name(&pkg.name) {
        let img = gtk4::Image::from_icon_name(&icon_name);
        img.set_pixel_size(size);
        img.set_valign(gtk4::Align::Center);
        return img.upcast();
    }

    let cached = cached_icon_path(&pkg.name);
    if cached.is_file() {
        let img = gtk4::Image::from_file(&cached);
        img.set_pixel_size(size);
        img.set_valign(gtk4::Align::Center);
        return img.upcast();
    }

    let slot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    slot.set_valign(gtk4::Align::Center);
    slot.set_halign(gtk4::Align::Center);

    let monogram = gtk4::Label::new(Some(&pkg.monogram()));
    monogram.add_css_class(if size >= 48 {
        "pkg-monogram"
    } else {
        "pkg-monogram-sm"
    });
    monogram.set_halign(gtk4::Align::Center);
    monogram.set_valign(gtk4::Align::Center);
    slot.append(&monogram);

    let pkg_name = pkg.name.clone();
    let slot_weak = slot.downgrade();
    let (tx, rx) = async_channel::bounded(1);
    runtime().spawn(async move {
        if let Some(path) = fetch_remote_icon(&pkg_name).await {
            let _ = tx.send(path).await;
        }
    });

    glib::spawn_future_local(async move {
        if let Ok(path) = rx.recv().await {
            if let Some(container) = slot_weak.upgrade() {
                while let Some(child) = container.first_child() {
                    container.remove(&child);
                }
                let img = gtk4::Image::from_file(&path);
                img.set_pixel_size(size);
                img.set_valign(gtk4::Align::Center);
                container.append(&img);
            }
        }
    });

    slot.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_icon_candidates_strips_aur_suffixes_and_adds_aliases() {
        let c = icon_candidates("zen-browser-avx2-bin");
        assert!(c.contains(&"zen-browser-avx2-bin".to_string()));
        assert!(c.contains(&"zen-browser-avx2".to_string()));
        assert!(c.contains(&"zen-browser".to_string()));

        let vsc = icon_candidates("visual-studio-code-bin");
        assert!(vsc.contains(&"visual-studio-code".to_string()));
        assert!(vsc.contains(&"vscode".to_string()));

        let obs = icon_candidates("obs-studio");
        assert!(obs.contains(&"com.obsproject.Studio".to_string()));
    }
}
