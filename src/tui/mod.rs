pub mod icons;
pub mod render;
pub mod state;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::backend::aur::AurClient;
use crate::backend::featured;
use crate::backend::pacman;
use crate::backend::runner::TaskRunnerHandle;
use crate::model::{PackageSource, SourceFilter, TaskEvent, TaskKind};
use crate::tui::icons::TuiIconCache;
use crate::tui::state::{ActiveTab, BackendMsg, InputMode, TuiState};

pub fn run_tui() -> io::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        orig_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_event_loop(&mut terminal, rt.handle());

    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();

    res
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    rt: &tokio::runtime::Handle,
) -> io::Result<()> {
    let aur = Arc::new(AurClient::new().map_err(|e| io::Error::other(e.to_string()))?);
    let (runner, task_rx) = TaskRunnerHandle::spawn(rt);
    let (msg_tx, mut msg_rx) = mpsc::unbounded_channel::<BackendMsg>();

    let mut state = TuiState::new();
    runner.set_helper_preference(state.config.aur_helper);
    let mut icon_cache = TuiIconCache::new();

    spawn_featured_page(rt, &aur, &msg_tx, &mut state, true);
    spawn_installed_load(rt, &msg_tx, &mut state);
    spawn_updates_load(rt, &aur, &msg_tx, &mut state);

    loop {
        while let Ok(msg) = msg_rx.try_recv() {
            handle_backend_msg(msg, &mut state, &mut icon_cache, rt, &aur, &msg_tx);
        }

        while let Ok(ev) = task_rx.try_recv() {
            let finished = matches!(ev, TaskEvent::Finished { .. });
            state.apply_task_event(&ev);
            if finished {
                spawn_installed_load(rt, &msg_tx, &mut state);
                spawn_updates_load(rt, &aur, &msg_tx, &mut state);
                if let Some(summary) = state.selected_summary() {
                    spawn_detail_load(rt, &aur, &msg_tx, &mut state, summary);
                }
            }
        }

        terminal.draw(|f| render::draw(f, &state, &mut icon_cache))?;

        for pkg_name in icon_cache.take_pending_remote() {
            let tx = msg_tx.clone();
            rt.spawn(async move {
                if let Some(path) = crate::backend::icons::fetch_remote_icon(&pkg_name).await {
                    let _ = tx.send(BackendMsg::IconFetched { pkg_name, path });
                }
            });
        }

        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if handle_key(key, &mut state, rt, &aur, &runner, &msg_tx) {
                    break;
                }
            }
        }
    }

    Ok(())
}

fn handle_backend_msg(
    msg: BackendMsg,
    state: &mut TuiState,
    icon_cache: &mut TuiIconCache,
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
) {
    match msg {
        BackendMsg::FeaturedPage {
            gen_id,
            page,
            pkgs,
            warning,
            has_more,
        } => {
            if state.search_gen != gen_id {
                return;
            }
            state.loading_search = false;
            state.loading_more = false;
            state.featured_page = page + 1;
            state.has_more = has_more;
            if let Some(w) = warning {
                state.status_notice = Some(w);
            }
            let was_empty = state.search_items.is_empty();
            for pkg in pkgs {
                if state.seen_names.insert(pkg.name.clone()) {
                    state.search_items.push(pkg);
                }
            }
            if was_empty && !state.search_items.is_empty() && state.tab == ActiveTab::Search {
                state.search_selected = 0;
                if let Some(summary) = state.selected_summary() {
                    spawn_detail_load(rt, aur, msg_tx, state, summary);
                }
            }
        }
        BackendMsg::SearchResults {
            gen_id,
            pkgs,
            warning,
        } => {
            if state.search_gen != gen_id {
                return;
            }
            state.loading_search = false;
            if let Some(w) = warning {
                state.status_notice = Some(w);
            }
            state.search_items = pkgs;
            state.search_selected = 0;
            if state.tab == ActiveTab::Search {
                if let Some(summary) = state.selected_summary() {
                    spawn_detail_load(rt, aur, msg_tx, state, summary);
                } else {
                    state.detail = None;
                }
            }
        }
        BackendMsg::InstalledLoaded {
            gen_id,
            pkgs,
            error,
        } => {
            if state.installed_gen != gen_id {
                return;
            }
            state.loading_installed = false;
            if let Some(e) = error {
                state.status_notice = Some(e);
            } else {
                state.all_installed = pkgs;
                state.apply_installed_text_filter();
                if state.tab == ActiveTab::Installed {
                    if let Some(summary) = state.selected_summary() {
                        spawn_detail_load(rt, aur, msg_tx, state, summary);
                    }
                }
            }
        }
        BackendMsg::UpdatesLoaded {
            gen_id,
            updates,
            warning,
        } => {
            if state.updates_gen != gen_id {
                return;
            }
            state.loading_updates = false;
            if let Some(w) = warning {
                state.status_notice = Some(w);
            }
            state.updates = updates;
            if state.updates_selected >= state.updates.len() {
                state.updates_selected = state.updates.len().saturating_sub(1);
            }
        }
        BackendMsg::DetailLoaded { gen_id, result } => {
            if state.detail_gen != gen_id {
                return;
            }
            state.loading_detail = false;
            match result {
                Ok(detail) => {
                    state.detail = Some(detail);
                    state.detail_scroll = 0;
                }
                Err(e) => {
                    state.detail = None;
                    state.status_notice = Some(format!("Detail error: {e}"));
                }
            }
        }
        BackendMsg::PkgbuildLoaded { gen_id, result } => {
            if state.detail_gen != gen_id {
                return;
            }
            state.loading_pkgbuild = false;
            match result {
                Ok(text) => state.pkgbuild_text = Some(text),
                Err(e) => {
                    state.pkgbuild_text = Some(format!("Failed to fetch PKGBUILD: {e}"));
                }
            }
        }
        BackendMsg::IconFetched { pkg_name, path } => {
            icon_cache.insert_fetched_icon(&pkg_name, path);
        }
    }
}

fn handle_key(
    key: KeyEvent,
    state: &mut TuiState,
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    runner: &TaskRunnerHandle,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
) -> bool {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return true;
    }

    state.status_notice = None;

    if state.show_settings {
        match key.code {
            KeyCode::Esc | KeyCode::Char('o') => {
                state.show_settings = false;
            }
            KeyCode::Char('j') | KeyCode::Down => {
                state.settings_selected = (state.settings_selected + 1) % 6;
            }
            KeyCode::Char('k') | KeyCode::Up => {
                state.settings_selected = if state.settings_selected == 0 {
                    5
                } else {
                    state.settings_selected - 1
                };
            }
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right | KeyCode::Left => {
                state.cycle_selected_setting();
                let _ = state.config.save();
                runner.set_helper_preference(state.config.aur_helper);
            }
            _ => {}
        }
        return false;
    }

    if state.input_mode == InputMode::Editing {
        match key.code {
            KeyCode::Esc => {
                state.input_mode = InputMode::Normal;
            }
            KeyCode::Enter => {
                state.input_mode = InputMode::Normal;
                if state.tab == ActiveTab::Search {
                    trigger_search_or_featured(rt, aur, msg_tx, state);
                }
            }
            KeyCode::Backspace => match state.tab {
                ActiveTab::Search => {
                    state.search_query.pop();
                }
                ActiveTab::Installed => {
                    state.installed_filter_text.pop();
                    state.apply_installed_text_filter();
                }
                ActiveTab::Updates => {}
            },
            KeyCode::Char(c) => match state.tab {
                ActiveTab::Search => {
                    state.search_query.push(c);
                }
                ActiveTab::Installed => {
                    state.installed_filter_text.push(c);
                    state.apply_installed_text_filter();
                }
                ActiveTab::Updates => {}
            },
            _ => {}
        }
        return false;
    }

    match key.code {
        KeyCode::Char('q') => return true,
        KeyCode::Char('1') => {
            state.tab = ActiveTab::Search;
            if let Some(summary) = state.selected_summary() {
                spawn_detail_load(rt, aur, msg_tx, state, summary);
            }
        }
        KeyCode::Char('2') => {
            state.tab = ActiveTab::Installed;
            if let Some(summary) = state.selected_summary() {
                spawn_detail_load(rt, aur, msg_tx, state, summary);
            }
        }
        KeyCode::Char('3') => {
            state.tab = ActiveTab::Updates;
        }
        KeyCode::Char('/') => {
            if matches!(state.tab, ActiveTab::Search | ActiveTab::Installed) {
                state.input_mode = InputMode::Editing;
            }
        }
        KeyCode::Char('j') | KeyCode::Down => {
            if state.move_selection(1) {
                on_selection_changed(rt, aur, msg_tx, state);
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            if state.move_selection(-1) {
                on_selection_changed(rt, aur, msg_tx, state);
            }
        }
        KeyCode::PageDown => {
            if state.move_selection(10) {
                on_selection_changed(rt, aur, msg_tx, state);
            }
        }
        KeyCode::PageUp => {
            if state.move_selection(-10) {
                on_selection_changed(rt, aur, msg_tx, state);
            }
        }
        KeyCode::Char('J') => {
            state.detail_scroll = state.detail_scroll.saturating_add(3);
        }
        KeyCode::Char('K') => {
            state.detail_scroll = state.detail_scroll.saturating_sub(3);
        }
        KeyCode::Char('s') => match state.tab {
            ActiveTab::Search => {
                state.cycle_source_filter();
                trigger_search_or_featured(rt, aur, msg_tx, state);
            }
            ActiveTab::Installed => {
                state.cycle_installed_filter();
                spawn_installed_load(rt, msg_tx, state);
            }
            ActiveTab::Updates => {}
        },
        KeyCode::Tab => {
            if state.tab == ActiveTab::Search {
                state.search_query.clear();
                state.next_category();
                spawn_featured_page(rt, aur, msg_tx, state, true);
            }
        }
        KeyCode::BackTab => {
            if state.tab == ActiveTab::Search {
                state.search_query.clear();
                state.prev_category();
                spawn_featured_page(rt, aur, msg_tx, state, true);
            }
        }
        KeyCode::Char('i') => {
            if let Some(ref detail) = state.detail {
                if detail.summary.installed {
                    runner.enqueue(TaskKind::Remove {
                        name: detail.summary.name.clone(),
                    });
                } else {
                    runner.enqueue(TaskKind::Install {
                        name: detail.summary.name.clone(),
                        source: detail.summary.source.clone(),
                    });
                }
            }
        }
        KeyCode::Char('u') => {
            if state.tab == ActiveTab::Updates {
                if let Some(item) = state.updates.get(state.updates_selected) {
                    runner.enqueue(TaskKind::UpdatePackage {
                        name: item.name.clone(),
                        source: item.source.clone(),
                    });
                }
            } else if let Some(ref detail) = state.detail {
                if detail.summary.installed {
                    runner.enqueue(TaskKind::UpdatePackage {
                        name: detail.summary.name.clone(),
                        source: detail.summary.source.clone(),
                    });
                }
            }
        }
        KeyCode::Char('U') => {
            runner.enqueue(TaskKind::UpdateAll);
        }
        KeyCode::Char('r') => match state.tab {
            ActiveTab::Search => trigger_search_or_featured(rt, aur, msg_tx, state),
            ActiveTab::Installed => spawn_installed_load(rt, msg_tx, state),
            ActiveTab::Updates => spawn_updates_load(rt, aur, msg_tx, state),
        },
        KeyCode::Char('p') => {
            if let Some(ref detail) = state.detail {
                if detail.summary.source.is_aur() {
                    state.show_pkgbuild = !state.show_pkgbuild;
                    state.detail_scroll = 0;
                    if state.show_pkgbuild && state.pkgbuild_text.is_none() {
                        let base = detail
                            .package_base
                            .clone()
                            .unwrap_or_else(|| detail.summary.name.clone());
                        spawn_pkgbuild_load(rt, aur, msg_tx, state, base);
                    }
                } else {
                    state.status_notice = Some("PKGBUILD preview is only for AUR packages".into());
                }
            }
        }
        KeyCode::Char('l') => {
            state.show_logs = !state.show_logs;
        }
        KeyCode::Char('o') => {
            state.show_settings = !state.show_settings;
        }
        KeyCode::Char('b') => {
            if state.config.layout == crate::config::LayoutMode::Sidebar {
                state.show_sidebar = !state.show_sidebar;
            }
        }
        KeyCode::Char('c') => {
            if state.task_running {
                runner.cancel_current();
            }
        }
        KeyCode::Char('f') => {
            let _ = std::process::Command::new("xdg-open")
                .arg("https://github.com/whilnew/flatstore")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            state.status_notice =
                Some("Opened https://github.com/whilnew/flatstore in browser".into());
        }
        _ => {}
    }

    false
}

fn on_selection_changed(
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
) {
    if state.should_load_more_discovery() {
        spawn_featured_page(rt, aur, msg_tx, state, false);
    }
    if let Some(summary) = state.selected_summary() {
        spawn_detail_load(rt, aur, msg_tx, state, summary);
    }
}

fn trigger_search_or_featured(
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
) {
    let query = state.search_query.trim().to_string();
    if query.is_empty() {
        spawn_featured_page(rt, aur, msg_tx, state, true);
        return;
    }

    state.in_discovery_mode = false;
    state.loading_search = true;
    state.loading_more = false;
    state.search_gen = state.search_gen.wrapping_add(1);
    let gen_id = state.search_gen;
    let filter = state.source_filter;

    let aur_c = Arc::clone(aur);
    let tx = msg_tx.clone();
    rt.spawn(async move {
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
                    aur_c.search_aur(&query, &installed_map).await
                } else {
                    Ok(Vec::new())
                }
            }
        );

        let mut combined = Vec::new();
        let mut warning = None;
        match official_res {
            Ok(pkgs) => combined.extend(pkgs.into_iter().take(150)),
            Err(e) => warning = Some(format!("Official error: {e}")),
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
        let _ = tx.send(BackendMsg::SearchResults {
            gen_id,
            pkgs: combined,
            warning,
        });
    });
}

fn spawn_featured_page(
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
    reset: bool,
) {
    if reset {
        state.in_discovery_mode = true;
        state.featured_page = 0;
        state.has_more = true;
        state.loading_search = true;
        state.loading_more = false;
        state.search_items.clear();
        state.seen_names.clear();
        state.search_selected = 0;
        state.search_gen = state.search_gen.wrapping_add(1);
    } else if state.loading_more || !state.has_more {
        return;
    }

    state.loading_more = true;
    let gen_id = state.search_gen;
    let page = state.featured_page;
    let filter = state.source_filter;
    let category = state.current_category();
    let seen = state.seen_names.clone();

    let aur_c = Arc::clone(aur);
    let tx = msg_tx.clone();
    rt.spawn(async move {
        let (pkgs, warning, has_more) =
            featured::load_featured_page(&aur_c, filter, category, page, &seen).await;
        let _ = tx.send(BackendMsg::FeaturedPage {
            gen_id,
            page,
            pkgs,
            warning,
            has_more,
        });
    });
}

fn spawn_installed_load(
    rt: &tokio::runtime::Handle,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
) {
    state.loading_installed = true;
    state.installed_gen = state.installed_gen.wrapping_add(1);
    let gen_id = state.installed_gen;
    let filter = state.installed_filter;
    let tx = msg_tx.clone();

    rt.spawn(async move {
        match pacman::list_installed(filter).await {
            Ok(pkgs) => {
                let _ = tx.send(BackendMsg::InstalledLoaded {
                    gen_id,
                    pkgs,
                    error: None,
                });
            }
            Err(e) => {
                let _ = tx.send(BackendMsg::InstalledLoaded {
                    gen_id,
                    pkgs: Vec::new(),
                    error: Some(format!("Installed list error: {e}")),
                });
            }
        }
    });
}

fn spawn_updates_load(
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
) {
    state.loading_updates = true;
    state.updates_gen = state.updates_gen.wrapping_add(1);
    let gen_id = state.updates_gen;
    let aur_c = Arc::clone(aur);
    let tx = msg_tx.clone();

    rt.spawn(async move {
        let (official_res, foreign_res) =
            tokio::join!(pacman::check_official_updates(), pacman::list_foreign_versions());
        let mut updates = Vec::new();
        let mut warning = None;
        match official_res {
            Ok(items) => updates.extend(items),
            Err(e) => warning = Some(format!("Official updates error: {e}")),
        }
        if let Ok(foreign) = foreign_res {
            match aur_c.check_aur_updates(&foreign).await {
                Ok(items) => updates.extend(items),
                Err(e) => {
                    let msg = format!("AUR updates error: {e}");
                    warning = Some(match warning {
                        Some(prev) => format!("{prev}; {msg}"),
                        None => msg,
                    });
                }
            }
        }
        updates.sort_by(|a, b| a.name.cmp(&b.name));
        let _ = tx.send(BackendMsg::UpdatesLoaded {
            gen_id,
            updates,
            warning,
        });
    });
}

fn spawn_detail_load(
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
    summary: crate::model::PackageSummary,
) {
    state.loading_detail = true;
    state.show_pkgbuild = false;
    state.pkgbuild_text = None;
    state.loading_pkgbuild = false;
    state.detail_scroll = 0;
    state.detail_gen = state.detail_gen.wrapping_add(1);
    let gen_id = state.detail_gen;

    let aur_c = Arc::clone(aur);
    let tx = msg_tx.clone();

    rt.spawn(async move {
        let installed_map = pacman::installed_versions_map().await.unwrap_or_default();
        let is_installed = installed_map.contains_key(&summary.name);
        let result = if summary.source.is_aur() {
            match aur_c.get_aur_detail(&summary.name, &installed_map).await {
                Ok(d) => Ok(d),
                Err(err) if is_installed => pacman::get_official_detail(&summary.name, true)
                    .await
                    .map(|mut d| {
                        d.summary.source = PackageSource::Aur;
                        d
                    })
                    .or(Err(err)),
                Err(err) => Err(err),
            }
        } else {
            pacman::get_official_detail(&summary.name, is_installed).await
        };

        let _ = tx.send(BackendMsg::DetailLoaded {
            gen_id,
            result: result.map_err(|e| e.to_string()),
        });
    });
}

fn spawn_pkgbuild_load(
    rt: &tokio::runtime::Handle,
    aur: &Arc<AurClient>,
    msg_tx: &mpsc::UnboundedSender<BackendMsg>,
    state: &mut TuiState,
    pkg_base: String,
) {
    state.loading_pkgbuild = true;
    let gen_id = state.detail_gen;
    let aur_c = Arc::clone(aur);
    let tx = msg_tx.clone();
    rt.spawn(async move {
        let res = aur_c
            .fetch_pkgbuild(&pkg_base)
            .await
            .map_err(|e| e.to_string());
        let _ = tx.send(BackendMsg::PkgbuildLoaded {
            gen_id,
            result: res,
        });
    });
}
