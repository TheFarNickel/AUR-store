use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

use crate::config::HelperPreference;
use crate::model::{TaskEvent, TaskKind};

const PACMAN_LOCK_PATH: &str = "/var/lib/pacman/db.lck";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelperKind {
    Paru,
    Yay,
    MakepkgFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

pub fn resolve_helper(pref: HelperPreference) -> HelperKind {
    match pref {
        HelperPreference::Auto => detect_helper(),
        HelperPreference::Paru => {
            if command_exists("paru") {
                HelperKind::Paru
            } else {
                detect_helper()
            }
        }
        HelperPreference::Yay => {
            if command_exists("yay") {
                HelperKind::Yay
            } else {
                detect_helper()
            }
        }
        HelperPreference::Makepkg => HelperKind::MakepkgFallback,
    }
}

pub fn active_helper_name(pref: HelperPreference) -> &'static str {
    match resolve_helper(pref) {
        HelperKind::Paru => "paru",
        HelperKind::Yay => "yay",
        HelperKind::MakepkgFallback => "makepkg",
    }
}

pub fn detect_helper() -> HelperKind {
    if command_exists("paru") {
        HelperKind::Paru
    } else if command_exists("yay") {
        HelperKind::Yay
    } else {
        HelperKind::MakepkgFallback
    }
}

fn command_exists(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join(bin);
                candidate.is_file()
            })
        })
        .unwrap_or(false)
}

pub fn is_pacman_db_locked(lock_path: &Path) -> bool {
    lock_path.exists()
}

pub fn build_command_spec(task: &TaskKind, helper: HelperKind) -> CommandSpec {
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();

    match task {
        TaskKind::Remove { name } => CommandSpec {
            program: "pkexec".into(),
            args: s(&["pacman", "-Rns", "--noconfirm", "--", name]),
        },
        TaskKind::Install { name, source } | TaskKind::UpdatePackage { name, source } => {
            if !source.is_aur() {
                CommandSpec {
                    program: "pkexec".into(),
                    args: s(&["pacman", "-S", "--noconfirm", "--needed", "--", name]),
                }
            } else {
                match helper {
                    HelperKind::Paru => CommandSpec {
                        program: "paru".into(),
                        args: s(&[
                            "-S",
                            "--noconfirm",
                            "--sudo",
                            "pkexec",
                            "--skipreview",
                            "--",
                            name,
                        ]),
                    },
                    HelperKind::Yay => CommandSpec {
                        program: "yay".into(),
                        args: s(&[
                            "-S",
                            "--noconfirm",
                            "--sudo",
                            "pkexec",
                            "--answerdiff",
                            "None",
                            "--answerclean",
                            "None",
                            "--",
                            name,
                        ]),
                    },
                    HelperKind::MakepkgFallback => CommandSpec {
                        program: "sh".into(),
                        args: vec![
                            "-c".into(),
                            "set -e; tmp=$(mktemp -d); trap 'rm -rf \"$tmp\"' EXIT; git clone --depth 1 \"https://aur.archlinux.org/$1.git\" \"$tmp/pkg\"; cd \"$tmp/pkg\"; PACMAN_AUTH=pkexec makepkg -si --noconfirm".into(),
                            "--".into(),
                            name.clone(),
                        ],
                    },
                }
            }
        }
        TaskKind::UpdateAll => match helper {
            HelperKind::Paru => CommandSpec {
                program: "paru".into(),
                args: s(&["-Syu", "--noconfirm", "--sudo", "pkexec", "--skipreview"]),
            },
            HelperKind::Yay => CommandSpec {
                program: "yay".into(),
                args: s(&[
                    "-Syu",
                    "--noconfirm",
                    "--sudo",
                    "pkexec",
                    "--answerdiff",
                    "None",
                    "--answerclean",
                    "None",
                ]),
            },
            HelperKind::MakepkgFallback => CommandSpec {
                program: "pkexec".into(),
                args: s(&["pacman", "-Syu", "--noconfirm"]),
            },
        },
    }
}

pub fn classify_exit_status(code: Option<i32>, cancelled: bool) -> (bool, String) {
    if cancelled {
        return (false, "Cancelled by user".to_string());
    }
    match code {
        Some(0) => (true, "Completed successfully".to_string()),
        Some(126) | Some(127) => (false, "Authentication cancelled".to_string()),
        Some(c) => (false, format!("Failed with exit code {c}")),
        None => (false, "Terminated by signal".to_string()),
    }
}

#[derive(Clone)]
pub struct TaskRunnerHandle {
    tx: mpsc::UnboundedSender<TaskKind>,
    pending: Arc<AtomicUsize>,
    cancel_slot: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    helper_pref: Arc<Mutex<HelperPreference>>,
    event_tx: async_channel::Sender<TaskEvent>,
}

impl TaskRunnerHandle {
    pub fn spawn(rt: &tokio::runtime::Handle) -> (Self, async_channel::Receiver<TaskEvent>) {
        let (tx, mut rx) = mpsc::unbounded_channel::<TaskKind>();
        let (event_tx, event_rx) = async_channel::unbounded::<TaskEvent>();
        let pending = Arc::new(AtomicUsize::new(0));
        let cancel_slot: Arc<Mutex<Option<oneshot::Sender<()>>>> = Arc::new(Mutex::new(None));
        let helper_pref = Arc::new(Mutex::new(HelperPreference::Auto));

        let worker_pending = Arc::clone(&pending);
        let worker_cancel = Arc::clone(&cancel_slot);
        let worker_helper = Arc::clone(&helper_pref);
        let worker_events = event_tx.clone();

        rt.spawn(async move {
            while let Some(task) = rx.recv().await {
                let remaining = worker_pending.fetch_sub(1, Ordering::SeqCst).saturating_sub(1);
                let _ = worker_events
                    .send(TaskEvent::QueueUpdated { pending: remaining })
                    .await;

                let pref = worker_helper
                    .lock()
                    .map(|g| *g)
                    .unwrap_or(HelperPreference::Auto);
                let helper = resolve_helper(pref);
                run_single_task(&task, helper, &worker_events, &worker_cancel).await;
            }
        });

        let handle = Self {
            tx,
            pending,
            cancel_slot,
            helper_pref,
            event_tx,
        };
        (handle, event_rx)
    }

    pub fn set_helper_preference(&self, pref: HelperPreference) {
        if let Ok(mut guard) = self.helper_pref.lock() {
            *guard = pref;
        }
    }

    pub fn enqueue(&self, task: TaskKind) {
        let count = self.pending.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self
            .event_tx
            .try_send(TaskEvent::QueueUpdated { pending: count });
        let _ = self.tx.send(task);
    }

    pub fn cancel_current(&self) {
        if let Ok(mut guard) = self.cancel_slot.lock() {
            if let Some(cancel_tx) = guard.take() {
                let _ = cancel_tx.send(());
            }
        }
    }
}

async fn run_single_task(
    task: &TaskKind,
    helper: HelperKind,
    events: &async_channel::Sender<TaskEvent>,
    cancel_slot: &Arc<Mutex<Option<oneshot::Sender<()>>>>,
) {
    let label = task.label();
    let _ = events
        .send(TaskEvent::Started {
            label: label.clone(),
        })
        .await;

    if is_pacman_db_locked(Path::new(PACMAN_LOCK_PATH)) {
        let _ = events
            .send(TaskEvent::LogLine(format!(
                "Error: {PACMAN_LOCK_PATH} exists. Another package manager may be running."
            )))
            .await;
        let _ = events
            .send(TaskEvent::Finished {
                label,
                success: false,
                message: "Pacman database is locked".to_string(),
            })
            .await;
        return;
    }

    let spec = build_command_spec(task, helper);
    let _ = events
        .send(TaskEvent::LogLine(format!(
            "$ {} {}",
            spec.program,
            spec.args.join(" ")
        )))
        .await;

    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let _ = events
                .send(TaskEvent::LogLine(format!("Failed to spawn process: {err}")))
                .await;
            let _ = events
                .send(TaskEvent::Finished {
                    label,
                    success: false,
                    message: format!("Could not start {}", spec.program),
                })
                .await;
            return;
        }
    };

    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    if let Ok(mut guard) = cancel_slot.lock() {
        *guard = Some(cancel_tx);
    }

    let stdout_task = child.stdout.take().map(|out| {
        let tx = events.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx.send(TaskEvent::LogLine(line)).await;
            }
        })
    });

    let stderr_task = child.stderr.take().map(|err| {
        let tx = events.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx.send(TaskEvent::LogLine(line)).await;
            }
        })
    });

    let mut cancelled = false;
    let status = tokio::select! {
        res = child.wait() => res.ok(),
        _ = &mut cancel_rx => {
            cancelled = true;
            let _ = events.send(TaskEvent::LogLine("==> Cancelling operation (SIGTERM)...".to_string())).await;
            terminate_process_group(&mut child).await
        }
    };

    if let Ok(mut guard) = cancel_slot.lock() {
        *guard = None;
    }

    for task in [stdout_task, stderr_task].into_iter().flatten() {
        if cancelled {
            let mut task = task;
            if tokio::time::timeout(Duration::from_millis(250), &mut task)
                .await
                .is_err()
            {
                task.abort();
            }
        } else {
            let _ = task.await;
        }
    }

    let code = status.and_then(|s| s.code());
    let (success, message) = classify_exit_status(code, cancelled);
    let _ = events
        .send(TaskEvent::Finished {
            label,
            success,
            message,
        })
        .await;
}

async fn terminate_process_group(
    child: &mut tokio::process::Child,
) -> Option<std::process::ExitStatus> {
    if let Some(pid) = child.id() {
        let pgid = -(pid as libc::pid_t);
        unsafe {
            libc::kill(pgid, libc::SIGTERM);
        }
        if let Ok(res) = tokio::time::timeout(Duration::from_secs(3), child.wait()).await {
            return res.ok();
        }
        unsafe {
            libc::kill(pgid, libc::SIGKILL);
        }
    } else {
        let _ = child.start_kill();
    }
    child.wait().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PackageSource, TaskKind};

    #[test]
    fn test_build_command_spec_official_install_and_remove() {
        let install = TaskKind::Install {
            name: "firefox".into(),
            source: PackageSource::Official("extra".into()),
        };
        let spec = build_command_spec(&install, HelperKind::Paru);
        assert_eq!(spec.program, "pkexec");
        assert_eq!(
            spec.args,
            vec!["pacman", "-S", "--noconfirm", "--needed", "--", "firefox"]
        );

        let remove = TaskKind::Remove {
            name: "firefox".into(),
        };
        let spec = build_command_spec(&remove, HelperKind::Paru);
        assert_eq!(spec.program, "pkexec");
        assert_eq!(
            spec.args,
            vec!["pacman", "-Rns", "--noconfirm", "--", "firefox"]
        );
    }

    #[test]
    fn test_build_command_spec_aur_paru_yay_and_fallback() {
        let install_aur = TaskKind::Install {
            name: "zen-browser-bin".into(),
            source: PackageSource::Aur,
        };

        let paru_spec = build_command_spec(&install_aur, HelperKind::Paru);
        assert_eq!(paru_spec.program, "paru");
        assert_eq!(
            paru_spec.args,
            vec![
                "-S",
                "--noconfirm",
                "--sudo",
                "pkexec",
                "--skipreview",
                "--",
                "zen-browser-bin"
            ]
        );

        let yay_spec = build_command_spec(&install_aur, HelperKind::Yay);
        assert_eq!(yay_spec.program, "yay");
        assert_eq!(
            yay_spec.args,
            vec![
                "-S",
                "--noconfirm",
                "--sudo",
                "pkexec",
                "--answerdiff",
                "None",
                "--answerclean",
                "None",
                "--",
                "zen-browser-bin"
            ]
        );

        let fallback_spec = build_command_spec(&install_aur, HelperKind::MakepkgFallback);
        assert_eq!(fallback_spec.program, "sh");
        assert_eq!(fallback_spec.args[0], "-c");
        assert!(fallback_spec.args[1].contains("makepkg -si --noconfirm"));

        let update_all_paru = build_command_spec(&TaskKind::UpdateAll, HelperKind::Paru);
        assert_eq!(update_all_paru.program, "paru");
        assert_eq!(
            update_all_paru.args,
            vec!["-Syu", "--noconfirm", "--sudo", "pkexec", "--skipreview"]
        );
    }

    #[test]
    fn test_classify_exit_status_pkexec_cancel_and_signal() {
        assert_eq!(
            classify_exit_status(Some(0), false),
            (true, "Completed successfully".to_string())
        );
        assert_eq!(
            classify_exit_status(Some(126), false),
            (false, "Authentication cancelled".to_string())
        );
        assert_eq!(
            classify_exit_status(Some(127), false),
            (false, "Authentication cancelled".to_string())
        );
        assert_eq!(
            classify_exit_status(Some(1), true),
            (false, "Cancelled by user".to_string())
        );
    }

    #[test]
    fn test_is_pacman_db_locked_with_temp_file() {
        let dir = std::env::temp_dir();
        let missing = dir.join("aur-store-nonexistent-db.lck");
        let _ = std::fs::remove_file(&missing);
        assert!(!is_pacman_db_locked(&missing));

        let present = dir.join("aur-store-test-db.lck");
        std::fs::write(&present, b"1234").unwrap();
        assert!(is_pacman_db_locked(&present));
        let _ = std::fs::remove_file(&present);
    }

    #[tokio::test]
    async fn test_terminate_process_group_sends_sigterm_cleanly() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 30 & wait"]);
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
        let mut child = cmd.spawn().expect("spawn sh");
        tokio::time::sleep(Duration::from_millis(50)).await;
        let status = tokio::time::timeout(Duration::from_secs(2), terminate_process_group(&mut child))
            .await
            .expect("process group should terminate promptly on SIGTERM");
        assert!(status.is_some());
    }
}
