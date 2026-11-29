use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use image::{DynamicImage, RgbaImage};
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;

use crate::backend::icons::{build_local_icon_index, icon_candidates};

const FLATSTORE_ICON_BYTES: &[u8] = include_bytes!("../../assets/flatstore-icon.png");

pub struct TuiIconCache {
    picker: Picker,
    icon_paths: HashMap<String, PathBuf>,
    list_cache: HashMap<String, Option<StatefulProtocol>>,
    detail_cache: HashMap<String, Option<StatefulProtocol>>,
    flatstore_proto: Option<Option<StatefulProtocol>>,
    requested_remote: HashSet<String>,
    pending_remote: Vec<String>,
}

impl TuiIconCache {
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::from_fontsize((8, 16)));
        Self {
            picker,
            icon_paths: build_local_icon_index(),
            list_cache: HashMap::new(),
            detail_cache: HashMap::new(),
            flatstore_proto: None,
            requested_remote: HashSet::new(),
            pending_remote: Vec::new(),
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

    pub fn take_pending_remote(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_remote)
    }

    pub fn insert_fetched_icon(&mut self, pkg_name: &str, path: PathBuf) {
        self.icon_paths.insert(pkg_name.to_lowercase(), path);
        self.list_cache.remove(pkg_name);
        self.detail_cache.remove(pkg_name);
    }

    pub fn get_list_protocol(&mut self, pkg_name: &str) -> Option<&mut StatefulProtocol> {
        if !self.list_cache.contains_key(pkg_name) {
            let proto = self
                .find_icon_path(pkg_name)
                .and_then(|p| decode_icon(&p))
                .map(|img| self.picker.new_resize_protocol(img));
            if proto.is_none() && self.requested_remote.insert(pkg_name.to_string()) {
                self.pending_remote.push(pkg_name.to_string());
            }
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
            if proto.is_none() && self.requested_remote.insert(pkg_name.to_string()) {
                self.pending_remote.push(pkg_name.to_string());
            }
            self.detail_cache.insert(pkg_name.to_string(), proto);
        }
        self.detail_cache.get_mut(pkg_name).and_then(|o| o.as_mut())
    }

    fn find_icon_path(&self, pkg_name: &str) -> Option<PathBuf> {
        for cand in icon_candidates(pkg_name) {
            let key = cand.to_lowercase();
            if let Some(p) = self.icon_paths.get(&key) {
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
