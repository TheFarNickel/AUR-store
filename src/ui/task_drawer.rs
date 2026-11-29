use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;

use crate::backend::runner::TaskRunnerHandle;
use crate::model::TaskEvent;

pub const MAX_LOG_LINES: usize = 2000;

pub fn trim_log_lines(text: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max_lines {
        return text.to_string();
    }
    lines[lines.len() - max_lines..].join("\n")
}

#[derive(Clone)]
pub struct TaskDrawer {
    root: gtk4::Box,
    revealer: gtk4::Revealer,
    toggle_btn: gtk4::ToggleButton,
    status_label: gtk4::Label,
    queue_label: gtk4::Label,
    progress: gtk4::ProgressBar,
    cancel_btn: gtk4::Button,
    text_view: gtk4::TextView,
    buffer: gtk4::TextBuffer,
    running: Rc<Cell<bool>>,
    pulse_source: Rc<RefCell<Option<glib::SourceId>>>,
}

impl TaskDrawer {
    pub fn new(runner: TaskRunnerHandle) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);

        let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        bar.add_css_class("task-drawer-bar");

        let toggle_btn = gtk4::ToggleButton::new();
        toggle_btn.set_icon_name("pan-up-symbolic");
        toggle_btn.set_tooltip_text(Some("Toggle operation log"));
        toggle_btn.add_css_class("flat");

        let status_label = gtk4::Label::new(Some("Idle"));
        status_label.set_xalign(0.0);
        status_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let queue_label = gtk4::Label::new(None);
        queue_label.add_css_class("dim-label");
        queue_label.set_visible(false);

        let progress = gtk4::ProgressBar::new();
        progress.set_hexpand(true);
        progress.set_valign(gtk4::Align::Center);
        progress.set_visible(false);

        let cancel_btn = gtk4::Button::with_label("Cancel");
        cancel_btn.add_css_class("destructive-action");
        cancel_btn.set_sensitive(false);

        bar.append(&toggle_btn);
        bar.append(&status_label);
        bar.append(&queue_label);
        bar.append(&progress);
        bar.append(&cancel_btn);

        let buffer = gtk4::TextBuffer::new(None);
        let text_view = gtk4::TextView::with_buffer(&buffer);
        text_view.set_editable(false);
        text_view.set_cursor_visible(false);
        text_view.set_monospace(true);
        text_view.set_wrap_mode(gtk4::WrapMode::WordChar);
        text_view.add_css_class("monospace-view");
        text_view.add_css_class("task-log-surface");

        let scrolled = gtk4::ScrolledWindow::builder()
            .min_content_height(150)
            .max_content_height(220)
            .vexpand(false)
            .child(&text_view)
            .build();

        let revealer = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideUp)
            .reveal_child(false)
            .child(&scrolled)
            .build();

        let rev_clone = revealer.clone();
        toggle_btn.connect_toggled(move |btn| {
            let active = btn.is_active();
            rev_clone.set_reveal_child(active);
            btn.set_icon_name(if active {
                "pan-down-symbolic"
            } else {
                "pan-up-symbolic"
            });
        });

        cancel_btn.connect_clicked(move |_| {
            runner.cancel_current();
        });

        root.append(&bar);
        root.append(&revealer);

        Self {
            root,
            revealer,
            toggle_btn,
            status_label,
            queue_label,
            progress,
            cancel_btn,
            text_view,
            buffer,
            running: Rc::new(Cell::new(false)),
            pulse_source: Rc::new(RefCell::new(None)),
        }
    }

    pub fn widget(&self) -> &gtk4::Box {
        &self.root
    }

    pub fn handle_event(&self, event: &TaskEvent) {
        match event {
            TaskEvent::Started { label } => {
                self.running.set(true);
                self.status_label.set_text(label);
                self.progress.set_visible(true);
                self.cancel_btn.set_sensitive(true);
                self.toggle_btn.set_active(true);
                self.revealer.set_reveal_child(true);
                self.append_log(&format!("\n==> {label}"));
                self.start_pulse();
            }
            TaskEvent::LogLine(line) => {
                self.append_log(line);
            }
            TaskEvent::Finished {
                label,
                success,
                message,
            } => {
                self.running.set(false);
                self.stop_pulse();
                self.progress.set_visible(false);
                self.cancel_btn.set_sensitive(false);
                let prefix = if *success { "Done" } else { "Failed" };
                self.status_label.set_text(&format!("{prefix}: {label}"));
                self.append_log(&format!("==> {prefix}: {message}"));
            }
            TaskEvent::QueueUpdated { pending } => {
                if *pending > 0 {
                    self.queue_label.set_text(&format!("(+{pending} queued)"));
                    self.queue_label.set_visible(true);
                } else {
                    self.queue_label.set_visible(false);
                }
            }
        }
    }

    fn append_log(&self, line: &str) {
        let mut end = self.buffer.end_iter();
        if self.buffer.char_count() > 0 {
            self.buffer.insert(&mut end, "\n");
        }
        self.buffer.insert(&mut end, line);

        let excess = (self.buffer.line_count() as usize).saturating_sub(MAX_LOG_LINES);
        if excess > 0 {
            let mut start = self.buffer.start_iter();
            if let Some(mut cut) = self.buffer.iter_at_line(excess as i32) {
                self.buffer.delete(&mut start, &mut cut);
            }
        }

        let mut end = self.buffer.end_iter();
        let mark = self.buffer.create_mark(None, &end, false);
        self.text_view.scroll_mark_onscreen(&mark);
        self.buffer.delete_mark(&mark);
        let _ = &mut end;
    }

    fn start_pulse(&self) {
        self.stop_pulse();
        let progress = self.progress.clone();
        let running = Rc::clone(&self.running);
        let id = glib::timeout_add_local(Duration::from_millis(120), move || {
            if running.get() {
                progress.pulse();
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        *self.pulse_source.borrow_mut() = Some(id);
    }

    fn stop_pulse(&self) {
        if let Some(id) = self.pulse_source.borrow_mut().take() {
            id.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trim_log_lines_caps_at_max_lines() {
        let short = "line1\nline2\nline3";
        assert_eq!(trim_log_lines(short, 2000), short);

        let long: String = (1..=2500)
            .map(|i| format!("line-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let trimmed = trim_log_lines(&long, 2000);
        let lines: Vec<&str> = trimmed.lines().collect();
        assert_eq!(lines.len(), 2000);
        assert_eq!(lines.first().copied(), Some("line-501"));
        assert_eq!(lines.last().copied(), Some("line-2500"));
    }
}
