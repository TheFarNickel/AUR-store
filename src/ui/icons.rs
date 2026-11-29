use std::collections::HashMap;
use std::sync::OnceLock;

use gtk4::prelude::*;

use crate::model::PackageSummary;

pub fn icon_candidates(pkg_name: &str) -> Vec<String> {
    let lower = pkg_name.to_lowercase();
    let mut out = Vec::new();
    let mut push_unique = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };

    push_unique(lower.clone());

    let mut stripped = lower.clone();
    for suffix in [
        "-bin",
        "-git",
        "-appimage",
        "-nightly",
        "-beta",
        "-avx2",
        "-desktop",
        "-wayland",
        "-gtk",
        "-qt",
        "-fresh",
        "-still",
    ] {
        if let Some(s) = stripped.strip_suffix(suffix) {
            stripped = s.to_string();
            push_unique(stripped.clone());
        }
    }

    let aliases: &[(&str, &[&str])] = &[
        ("visual-studio-code", &["visual-studio-code", "vscode", "code"]),
        ("code", &["visual-studio-code", "vscode", "code"]),
        ("obs-studio", &["com.obsproject.Studio", "obs", "obs-studio"]),
        ("telegram", &["telegram", "org.telegram.desktop", "telegram-desktop"]),
        ("zen-browser", &["zen-browser", "zen", "app.zen_browser.zen"]),
        ("brave", &["brave-browser", "brave", "brave-desktop"]),
        ("neovim", &["nvim", "neovim"]),
        ("libreoffice", &["libreoffice-startcenter", "libreoffice-writer"]),
        ("localsend", &["localsend", "org.localsend.localsend_app"]),
        ("spotify", &["spotify", "spotify-client"]),
        ("discord", &["discord", "com.discordapp.Discord"]),
        ("bitwarden", &["bitwarden", "com.bitwarden.desktop"]),
        ("steam", &["steam", "steam-launcher"]),
        ("zed", &["zed", "dev.zed.Zed"]),
        ("ghostty", &["com.mitchellh.ghostty", "ghostty"]),
        ("alacritty", &["Alacritty", "alacritty"]),
        ("timeshift", &["timeshift"]),
        ("fastfetch", &["utilities-terminal"]),
        ("btop", &["utilities-system-monitor", "btop"]),
    ];

    for (key, vals) in aliases {
        if lower == *key || stripped == *key {
            for v in *vals {
                push_unique((*v).to_string());
            }
        }
    }

    if let Some(desktop_icon) = desktop_icon_map()
        .get(&lower)
        .or_else(|| desktop_icon_map().get(&stripped))
    {
        push_unique(desktop_icon.clone());
    }

    out
}

fn desktop_icon_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::new();
        let dirs = [
            std::path::PathBuf::from("/usr/share/applications"),
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".local/share/applications"))
                .unwrap_or_default(),
        ];

        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let mut in_entry = false;
                let mut icon = None;
                let mut name = None;
                for line in content.lines() {
                    let line = line.trim();
                    if line.starts_with('[') {
                        in_entry = line == "[Desktop Entry]";
                        continue;
                    }
                    if !in_entry {
                        continue;
                    }
                    if let Some(v) = line.strip_prefix("Icon=") {
                        icon = Some(v.trim().to_string());
                    } else if let Some(v) = line.strip_prefix("Name=") {
                        name = Some(v.trim().to_lowercase());
                    }
                }
                if let Some(icon_val) = icon {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        map.entry(stem.to_lowercase()).or_insert_with(|| icon_val.clone());
                    }
                    if let Some(n) = name {
                        map.entry(n).or_insert(icon_val);
                    }
                }
            }
        }
        map
    })
}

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

    let monogram = gtk4::Label::new(Some(&pkg.monogram()));
    monogram.add_css_class(if size >= 48 {
        "pkg-monogram"
    } else {
        "pkg-monogram-sm"
    });
    monogram.set_halign(gtk4::Align::Center);
    monogram.set_valign(gtk4::Align::Center);
    monogram.upcast()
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
