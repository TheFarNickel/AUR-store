use std::collections::HashMap;
use std::path::{Path, PathBuf};

use image::{DynamicImage, RgbaImage};
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;

const FLATSTORE_ICON_BYTES: &[u8] = include_bytes!("../../assets/flatstore-icon.png");

pub struct TuiIconCache {
    picker: Picker,
    icon_paths: HashMap<String, PathBuf>,
    desktop_icons: HashMap<String, String>,
    list_cache: HashMap<String, Option<StatefulProtocol>>,
    detail_cache: HashMap<String, Option<StatefulProtocol>>,
    flatstore_proto: Option<Option<StatefulProtocol>>,
}

impl TuiIconCache {
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::from_fontsize((8, 16)));
        Self {
            picker,
            icon_paths: build_icon_index(),
            desktop_icons: build_desktop_icon_map(),
            list_cache: HashMap::new(),
            detail_cache: HashMap::new(),
            flatstore_proto: None,
        }
    }

    pub fn flatstore_protocol(&mut self) -> Option<&mut StatefulProtocol> {
        if self.flatstore_proto.is_none() {
            let proto = image::load_from_memory(FLATSTORE_ICON_BYTES)
                .ok()
                .map(|img| self.picker.new_resize_protocol(img.thumbnail(64, 64)));
            self.flatstore_proto = Some(proto);
        }
        self.flatstore_proto.as_mut().and_then(|o| o.as_mut())
    }

    pub fn protocol_name(&self) -> &'static str {
        match self.picker.protocol_type() {
            ProtocolType::Kitty => "Kitty",
            ProtocolType::Sixel => "Sixel",
            ProtocolType::Iterm2 => "iTerm2",
            ProtocolType::Halfblocks => "Halfblocks",
        }
    }

    pub fn get_list_protocol(&mut self, pkg_name: &str) -> Option<&mut StatefulProtocol> {
        if !self.list_cache.contains_key(pkg_name) {
            let proto = self
                .find_icon_path(pkg_name)
                .and_then(|p| decode_icon(&p))
                .map(|img| self.picker.new_resize_protocol(img));
            self.list_cache.insert(pkg_name.to_string(), proto);
        }
        self.list_cache.get_mut(pkg_name).and_then(|o| o.as_mut())
    }

    pub fn get_detail_protocol(&mut self, pkg_name: &str) -> Option<&mut StatefulProtocol> {
        if !self.detail_cache.contains_key(pkg_name) {
            let proto = self
                .find_icon_path(pkg_name)
                .and_then(|p| decode_icon(&p))
                .map(|img| self.picker.new_resize_protocol(img));
            self.detail_cache.insert(pkg_name.to_string(), proto);
        }
        self.detail_cache.get_mut(pkg_name).and_then(|o| o.as_mut())
    }

    fn find_icon_path(&self, pkg_name: &str) -> Option<PathBuf> {
        for cand in icon_candidates(pkg_name, &self.desktop_icons) {
            if let Some(p) = self.icon_paths.get(&cand) {
                return Some(p.clone());
            }
            let as_path = Path::new(&cand);
            if as_path.is_absolute() && as_path.is_file() {
                return Some(as_path.to_path_buf());
            }
        }
        None
    }
}

pub fn icon_candidates(pkg_name: &str, desktop_icons: &HashMap<String, String>) -> Vec<String> {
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
        ("obs-studio", &["com.obsproject.studio", "obs", "obs-studio"]),
        ("telegram", &["telegram", "org.telegram.desktop", "telegram-desktop"]),
        ("zen-browser", &["zen-browser", "zen", "app.zen_browser.zen"]),
        ("brave", &["brave-browser", "brave", "brave-desktop"]),
        ("neovim", &["nvim", "neovim"]),
        ("libreoffice", &["libreoffice-startcenter", "libreoffice-writer"]),
        ("localsend", &["localsend", "org.localsend.localsend_app"]),
        ("spotify", &["spotify", "spotify-client"]),
        ("discord", &["discord", "com.discordapp.discord"]),
        ("bitwarden", &["bitwarden", "com.bitwarden.desktop"]),
        ("steam", &["steam", "steam-launcher"]),
        ("zed", &["zed", "dev.zed.zed"]),
        ("ghostty", &["com.mitchellh.ghostty", "ghostty"]),
        ("alacritty", &["alacritty"]),
        ("timeshift", &["timeshift"]),
        ("btop", &["btop", "utilities-system-monitor"]),
        ("fastfetch", &["utilities-terminal"]),
    ];

    for (key, vals) in aliases {
        if lower == *key || stripped == *key {
            for v in *vals {
                push_unique((*v).to_string());
            }
        }
    }

    if let Some(icon) = desktop_icons
        .get(&lower)
        .or_else(|| desktop_icons.get(&stripped))
    {
        push_unique(icon.to_lowercase());
    }

    out
}

fn build_icon_index() -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    let mut dirs = vec![
        PathBuf::from("/usr/share/icons/Papirus/64x64/apps"),
        PathBuf::from("/usr/share/icons/Papirus-Dark/64x64/apps"),
        PathBuf::from("/usr/share/icons/Papirus/48x48/apps"),
        PathBuf::from("/usr/share/icons/hicolor/128x128/apps"),
        PathBuf::from("/usr/share/icons/hicolor/256x256/apps"),
        PathBuf::from("/usr/share/icons/hicolor/64x64/apps"),
        PathBuf::from("/usr/share/icons/hicolor/48x48/apps"),
        PathBuf::from("/usr/share/icons/hicolor/scalable/apps"),
        PathBuf::from("/usr/share/icons/breeze/apps/48"),
        PathBuf::from("/usr/share/pixmaps"),
    ];

    if let Some(home) = std::env::var_os("HOME") {
        let h = PathBuf::from(home);
        dirs.insert(0, h.join(".local/share/icons/hicolor/256x256/apps"));
        dirs.insert(1, h.join(".local/share/icons/hicolor/scalable/apps"));
    }

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !matches!(ext.to_ascii_lowercase().as_str(), "png" | "svg") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                map.entry(stem.to_lowercase()).or_insert(path);
            }
        }
    }

    map
}

fn build_desktop_icon_map() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut dirs = vec![PathBuf::from("/usr/share/applications")];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }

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
                    map.entry(stem.to_lowercase())
                        .or_insert_with(|| icon_val.clone());
                }
                if let Some(n) = name {
                    map.entry(n).or_insert(icon_val);
                }
            }
        }
    }

    map
}

fn decode_icon(path: &Path) -> Option<DynamicImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "svg" {
        return decode_svg(path, 64);
    }

    let img = image::open(path).ok()?;
    if img.width() > 64 || img.height() > 64 {
        Some(img.thumbnail(64, 64))
    } else {
        Some(img)
    }
}

fn decode_svg(path: &Path, size: u32) -> Option<DynamicImage> {
    let data = std::fs::read(path).ok()?;
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let tree_size = tree.size();
    let scale = (size as f32 / tree_size.width()).min(size as f32 / tree_size.height());
    let tx = (size as f32 - tree_size.width() * scale) * 0.5;
    let ty = (size as f32 - tree_size.height() * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for px in pixmap.pixels() {
        let c = px.demultiply();
        rgba.push(c.red());
        rgba.push(c.green());
        rgba.push(c.blue());
        rgba.push(c.alpha());
    }

    let buf = RgbaImage::from_raw(size, size, rgba)?;
    Some(DynamicImage::ImageRgba8(buf))
}
