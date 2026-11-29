use std::collections::HashSet;

use crate::backend::featured::Category;
use crate::config::AppConfig;
use crate::model::{
    InstalledFilter, PackageDetail, PackageSummary, SourceFilter, TaskEvent, UpdateItem,
};

pub const TUI_MAX_LOG_LINES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Search,
    Installed,
    Updates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Editing,
}

pub enum BackendMsg {
    FeaturedPage {
        gen_id: u64,
        page: usize,
        pkgs: Vec<PackageSummary>,
        warning: Option<String>,
        has_more: bool,
    },
    SearchResults {
        gen_id: u64,
        pkgs: Vec<PackageSummary>,
        warning: Option<String>,
    },
    InstalledLoaded {
        gen_id: u64,
        pkgs: Vec<PackageSummary>,
        error: Option<String>,
    },
    UpdatesLoaded {
        gen_id: u64,
        updates: Vec<UpdateItem>,
        warning: Option<String>,
    },
    DetailLoaded {
        gen_id: u64,
        result: Result<PackageDetail, String>,
    },
    PkgbuildLoaded {
        gen_id: u64,
        result: Result<String, String>,
    },
    IconFetched {
        pkg_name: String,
        path: std::path::PathBuf,
    },
}

pub struct TuiState {
    pub tab: ActiveTab,
    pub input_mode: InputMode,
    pub search_query: String,
    pub installed_filter_text: String,

    pub source_filter: SourceFilter,
    pub category_idx: usize,
    pub installed_filter: InstalledFilter,

    pub search_items: Vec<PackageSummary>,
    pub seen_names: HashSet<String>,
    pub search_selected: usize,
    pub in_discovery_mode: bool,
    pub featured_page: usize,
    pub has_more: bool,
    pub loading_search: bool,
    pub loading_more: bool,
    pub search_gen: u64,

    pub all_installed: Vec<PackageSummary>,
    pub visible_installed: Vec<PackageSummary>,
    pub installed_selected: usize,
    pub loading_installed: bool,
    pub installed_gen: u64,

    pub updates: Vec<UpdateItem>,
    pub updates_selected: usize,
    pub loading_updates: bool,
    pub updates_gen: u64,

    pub detail: Option<PackageDetail>,
    pub loading_detail: bool,
    pub detail_gen: u64,
    pub detail_scroll: u16,

    pub show_pkgbuild: bool,
    pub pkgbuild_text: Option<String>,
    pub loading_pkgbuild: bool,

    pub show_logs: bool,
    pub task_running: bool,
    pub task_status: String,
    pub task_pending: usize,
    pub logs: Vec<String>,

    pub status_notice: Option<String>,
    pub config: AppConfig,
    pub show_sidebar: bool,
    pub show_settings: bool,
    pub settings_selected: usize,
}

impl Default for TuiState {
    fn default() -> Self {
        Self::new()
    }
}

impl TuiState {
    pub fn new() -> Self {
        let config = AppConfig::load();
        let source_filter = config.default_source.to_source_filter();
        Self {
            tab: ActiveTab::Search,
            input_mode: InputMode::Normal,
            search_query: String::new(),
            installed_filter_text: String::new(),
            source_filter,
            category_idx: 0,
            installed_filter: InstalledFilter::All,
            search_items: Vec::new(),
            seen_names: HashSet::new(),
            search_selected: 0,
            in_discovery_mode: true,
            featured_page: 0,
            has_more: true,
            loading_search: true,
            loading_more: false,
            search_gen: 0,
            all_installed: Vec::new(),
            visible_installed: Vec::new(),
            installed_selected: 0,
            loading_installed: true,
            installed_gen: 0,
            updates: Vec::new(),
            updates_selected: 0,
            loading_updates: true,
            updates_gen: 0,
            detail: None,
            loading_detail: false,
            detail_gen: 0,
            detail_scroll: 0,
            show_pkgbuild: false,
            pkgbuild_text: None,
            loading_pkgbuild: false,
            show_logs: false,
            task_running: false,
            task_status: "Idle".to_string(),
            task_pending: 0,
            logs: Vec::new(),
            status_notice: None,
            config,
            show_sidebar: false,
            show_settings: false,
            settings_selected: 0,
        }
    }

    pub fn cycle_selected_setting(&mut self) {
        match self.settings_selected {
            0 => self.config.layout = self.config.layout.toggle(),
            1 => self.config.theme = self.config.theme.next(),
            2 => self.config.aur_helper = self.config.aur_helper.next(),
            3 => self.config.default_source = self.config.default_source.next(),
            4 => self.config.tui_icons = !self.config.tui_icons,
            5 => self.config.show_promo = !self.config.show_promo,
            _ => {}
        }
    }

    pub fn current_category(&self) -> Category {
        Category::ALL[self.category_idx % Category::ALL.len()]
    }

    pub fn cycle_source_filter(&mut self) {
        self.source_filter = match self.source_filter {
            SourceFilter::All => SourceFilter::Official,
            SourceFilter::Official => SourceFilter::Aur,
            SourceFilter::Aur => SourceFilter::All,
        };
    }

    pub fn cycle_installed_filter(&mut self) {
        self.installed_filter = match self.installed_filter {
            InstalledFilter::All => InstalledFilter::Explicit,
            InstalledFilter::Explicit => InstalledFilter::Foreign,
            InstalledFilter::Foreign => InstalledFilter::All,
        };
    }

    pub fn next_category(&mut self) {
        self.category_idx = (self.category_idx + 1) % Category::ALL.len();
    }

    pub fn prev_category(&mut self) {
        if self.category_idx == 0 {
            self.category_idx = Category::ALL.len() - 1;
        } else {
            self.category_idx -= 1;
        }
    }

    pub fn current_list_len(&self) -> usize {
        match self.tab {
            ActiveTab::Search => self.search_items.len(),
            ActiveTab::Installed => self.visible_installed.len(),
            ActiveTab::Updates => self.updates.len(),
        }
    }

    pub fn selected_index(&self) -> usize {
        match self.tab {
            ActiveTab::Search => self.search_selected,
            ActiveTab::Installed => self.installed_selected,
            ActiveTab::Updates => self.updates_selected,
        }
    }

    pub fn move_selection(&mut self, delta: isize) -> bool {
        let len = self.current_list_len();
        if len == 0 {
            return false;
        }
        let cur = self.selected_index() as isize;
        let next = (cur + delta).clamp(0, (len - 1) as isize) as usize;
        if next == cur as usize {
            return false;
        }
        match self.tab {
            ActiveTab::Search => self.search_selected = next,
            ActiveTab::Installed => self.installed_selected = next,
            ActiveTab::Updates => self.updates_selected = next,
        }
        true
    }

    pub fn selected_summary(&self) -> Option<PackageSummary> {
        match self.tab {
            ActiveTab::Search => self.search_items.get(self.search_selected).cloned(),
            ActiveTab::Installed => self.visible_installed.get(self.installed_selected).cloned(),
            ActiveTab::Updates => None,
        }
    }

    pub fn should_load_more_discovery(&self) -> bool {
        self.tab == ActiveTab::Search
            && self.in_discovery_mode
            && !self.loading_more
            && !self.loading_search
            && self.has_more
            && !self.search_items.is_empty()
            && self.search_selected + 6 >= self.search_items.len()
    }

    pub fn apply_installed_text_filter(&mut self) {
        let needle = self.installed_filter_text.trim().to_lowercase();
        self.visible_installed = self
            .all_installed
            .iter()
            .filter(|p| {
                needle.is_empty()
                    || p.name.to_lowercase().contains(&needle)
                    || p.description.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
        if self.installed_selected >= self.visible_installed.len() {
            self.installed_selected = self.visible_installed.len().saturating_sub(1);
        }
    }

    pub fn apply_task_event(&mut self, event: &TaskEvent) {
        match event {
            TaskEvent::Started { label } => {
                self.task_running = true;
                self.task_status = label.clone();
                self.show_logs = true;
                self.push_log(format!("==> {label}"));
            }
            TaskEvent::LogLine(line) => {
                self.push_log(line.clone());
            }
            TaskEvent::Finished {
                label,
                success,
                message,
            } => {
                self.task_running = false;
                let prefix = if *success { "Done" } else { "Failed" };
                self.task_status = format!("{prefix}: {label}");
                self.push_log(format!("==> {prefix}: {message}"));
                self.status_notice = Some(format!("{prefix}: {label} — {message}"));
            }
            TaskEvent::QueueUpdated { pending } => {
                self.task_pending = *pending;
            }
        }
    }

    pub fn push_log(&mut self, line: String) {
        self.logs.push(line);
        if self.logs.len() > TUI_MAX_LOG_LINES {
            let excess = self.logs.len() - TUI_MAX_LOG_LINES;
            self.logs.drain(0..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PackageSource;

    fn pkg(name: &str) -> PackageSummary {
        PackageSummary {
            name: name.into(),
            version: "1.0-1".into(),
            description: "test".into(),
            source: PackageSource::Aur,
            installed: false,
            installed_version: None,
            votes: Some(10),
            popularity: Some(1.0),
            out_of_date: None,
        }
    }

    #[test]
    fn test_cycle_filters_and_categories() {
        let mut st = TuiState::new();
        assert_eq!(st.source_filter, SourceFilter::All);
        st.cycle_source_filter();
        assert_eq!(st.source_filter, SourceFilter::Official);
        st.cycle_source_filter();
        assert_eq!(st.source_filter, SourceFilter::Aur);
        st.cycle_source_filter();
        assert_eq!(st.source_filter, SourceFilter::All);

        assert_eq!(st.current_category(), Category::All);
        st.next_category();
        assert_eq!(st.current_category(), Category::Browsers);
        st.prev_category();
        assert_eq!(st.current_category(), Category::All);
    }

    #[test]
    fn test_move_selection_and_infinite_scroll_trigger() {
        let mut st = TuiState::new();
        st.loading_search = false;
        st.search_items = (0..10).map(|i| pkg(&format!("pkg-{i}"))).collect();

        assert!(!st.should_load_more_discovery());
        assert!(st.move_selection(5));
        assert_eq!(st.search_selected, 5);
        assert!(st.should_load_more_discovery());

        assert!(st.move_selection(100));
        assert_eq!(st.search_selected, 9);
    }

    #[test]
    fn test_log_buffer_caps_at_max_lines() {
        let mut st = TuiState::new();
        for i in 0..(TUI_MAX_LOG_LINES + 50) {
            st.push_log(format!("line-{i}"));
        }
        assert_eq!(st.logs.len(), TUI_MAX_LOG_LINES);
        assert_eq!(st.logs.first().map(String::as_str), Some("line-50"));
    }
}
