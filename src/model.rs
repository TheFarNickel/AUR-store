use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageSource {
    Official(String),
    Aur,
}

impl PackageSource {
    pub fn label(&self) -> &str {
        match self {
            PackageSource::Official(repo) => repo.as_str(),
            PackageSource::Aur => "AUR",
        }
    }

    pub fn is_aur(&self) -> bool {
        matches!(self, PackageSource::Aur)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackageSummary {
    pub name: String,
    pub version: String,
    pub description: String,
    pub source: PackageSource,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub votes: Option<u32>,
    pub popularity: Option<f64>,
    pub out_of_date: Option<i64>,
}

impl PackageSummary {
    pub fn monogram(&self) -> String {
        self.name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackageDetail {
    pub summary: PackageSummary,
    pub package_base: Option<String>,
    pub url: Option<String>,
    pub maintainer: Option<String>,
    pub licenses: Vec<String>,
    pub depends: Vec<String>,
    pub make_depends: Vec<String>,
    pub opt_depends: Vec<String>,
    pub installed_size: Option<String>,
    pub download_size: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateItem {
    pub name: String,
    pub old_version: String,
    pub new_version: String,
    pub source: PackageSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFilter {
    All,
    Official,
    Aur,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledFilter {
    All,
    Explicit,
    Foreign,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskKind {
    Install { name: String, source: PackageSource },
    Remove { name: String },
    UpdateAll,
    UpdatePackage { name: String, source: PackageSource },
}

impl TaskKind {
    pub fn label(&self) -> String {
        match self {
            TaskKind::Install { name, .. } => format!("Installing {name}"),
            TaskKind::Remove { name } => format!("Removing {name}"),
            TaskKind::UpdateAll => "Updating all packages".to_string(),
            TaskKind::UpdatePackage { name, .. } => format!("Updating {name}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskEvent {
    Started {
        label: String,
    },
    LogLine(String),
    Finished {
        label: String,
        success: bool,
        message: String,
    },
    QueueUpdated {
        pending: usize,
    },
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Command `{cmd}` failed: {message}")]
    Command { cmd: String, message: String },

    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("AUR RPC error: {0}")]
    AurRpc(String),

    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Package not found: {0}")]
    NotFound(String),

    #[error("Pacman database is locked (/var/lib/pacman/db.lck)")]
    DbLocked,

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_package_source_label_and_is_aur() {
        let aur = PackageSource::Aur;
        assert_eq!(aur.label(), "AUR");
        assert!(aur.is_aur());

        let extra = PackageSource::Official("extra".to_string());
        assert_eq!(extra.label(), "extra");
        assert!(!extra.is_aur());
    }

    #[test]
    fn test_task_kind_labels() {
        let install = TaskKind::Install {
            name: "zen-browser-bin".into(),
            source: PackageSource::Aur,
        };
        assert_eq!(install.label(), "Installing zen-browser-bin");

        let remove = TaskKind::Remove {
            name: "firefox".into(),
        };
        assert_eq!(remove.label(), "Removing firefox");

        let update_all = TaskKind::UpdateAll;
        assert_eq!(update_all.label(), "Updating all packages");

        let update_one = TaskKind::UpdatePackage {
            name: "ripgrep".into(),
            source: PackageSource::Official("extra".into()),
        };
        assert_eq!(update_one.label(), "Updating ripgrep");
    }

    #[test]
    fn test_package_summary_monogram() {
        let pkg = PackageSummary {
            name: "zen-browser-bin".into(),
            version: "1.7.6b-1".into(),
            description: "Browser".into(),
            source: PackageSource::Aur,
            installed: false,
            installed_version: None,
            votes: Some(412),
            popularity: Some(18.42),
            out_of_date: None,
        };
        assert_eq!(pkg.monogram(), "Z");
    }
}
