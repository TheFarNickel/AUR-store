use std::collections::HashSet;

use crate::backend::aur::AurClient;
use crate::backend::pacman;
use crate::model::{PackageSummary, SourceFilter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    All,
    Browsers,
    Development,
    Gaming,
    Media,
    ChatOffice,
    Utilities,
}

impl Category {
    pub const ALL: &'static [Category] = &[
        Category::All,
        Category::Browsers,
        Category::Development,
        Category::Gaming,
        Category::Media,
        Category::ChatOffice,
        Category::Utilities,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::All => "All",
            Category::Browsers => "Browsers",
            Category::Development => "Dev",
            Category::Gaming => "Gaming",
            Category::Media => "Media",
            Category::ChatOffice => "Chat & Office",
            Category::Utilities => "Utilities",
        }
    }
}

struct CuratedPage {
    official: &'static [&'static str],
    aur: &'static [&'static str],
}

const ALL_CURATED: &[CuratedPage] = &[
    CuratedPage {
        official: &[
            "firefox",
            "vlc",
            "gimp",
            "blender",
            "obs-studio",
            "discord",
            "neovim",
            "zed",
            "ghostty",
            "obsidian",
            "bitwarden",
            "steam",
            "btop",
            "fastfetch",
        ],
        aur: &[
            "zen-browser-bin",
            "visual-studio-code-bin",
            "brave-bin",
            "spotify",
            "localsend-bin",
            "google-chrome",
        ],
    },
    CuratedPage {
        official: &[
            "alacritty",
            "kitty",
            "wezterm",
            "tmux",
            "starship",
            "ripgrep",
            "fd",
            "bat",
            "eza",
            "lazygit",
            "docker",
            "podman",
            "dbeaver",
            "github-cli",
            "helix",
            "gparted",
        ],
        aur: &[
            "cursor-bin",
            "postman-bin",
            "insomnia-bin",
            "jetbrains-toolbox",
            "timeshift",
            "paru",
        ],
    },
    CuratedPage {
        official: &[
            "inkscape",
            "krita",
            "kdenlive",
            "audacity",
            "mpv",
            "handbrake",
            "darktable",
            "rawtherapee",
            "shotcut",
            "haruna",
            "easyeffects",
            "yt-dlp",
            "ffmpeg",
        ],
        aur: &[
            "figma-linux-bin",
            "aseprite",
            "stremio",
            "freetube-bin",
            "pinta",
        ],
    },
    CuratedPage {
        official: &[
            "telegram-desktop",
            "signal-desktop",
            "thunderbird",
            "libreoffice-fresh",
            "calibre",
            "okular",
            "foliate",
            "syncthing",
            "nextcloud-client",
            "rclone",
            "filezilla",
        ],
        aur: &[
            "slack-desktop",
            "onlyoffice-bin",
            "anki-bin",
            "zotero-bin",
            "logseq-desktop-bin",
            "notion-app-electron",
        ],
    },
    CuratedPage {
        official: &[
            "lutris",
            "mangohud",
            "gamemode",
            "retroarch",
            "dolphin-emu",
            "wine",
            "winetricks",
            "goverlay",
            "openrgb",
        ],
        aur: &[
            "heroic-games-launcher-bin",
            "bottles",
            "protonup-qt",
            "prismlauncher",
            "rpcs3-bin",
            "pcsx2-latest-bin",
        ],
    },
];

const BROWSERS_CURATED: &[CuratedPage] = &[CuratedPage {
    official: &[
        "firefox",
        "chromium",
        "vivaldi",
        "epiphany",
        "falkon",
        "qutebrowser",
        "lynx",
    ],
    aur: &[
        "zen-browser-bin",
        "brave-bin",
        "google-chrome",
        "librewolf-bin",
        "floorp-bin",
        "thorium-browser-bin",
        "waterfox-bin",
        "mullvad-browser-bin",
        "tor-browser-bin",
    ],
}];

const DEV_CURATED: &[CuratedPage] = &[CuratedPage {
    official: &[
        "neovim",
        "zed",
        "ghostty",
        "alacritty",
        "kitty",
        "wezterm",
        "tmux",
        "helix",
        "lazygit",
        "docker",
        "podman",
        "dbeaver",
        "github-cli",
        "ripgrep",
        "fd",
        "bat",
        "starship",
    ],
    aur: &[
        "visual-studio-code-bin",
        "cursor-bin",
        "postman-bin",
        "insomnia-bin",
        "jetbrains-toolbox",
        "vscodium-bin",
    ],
}];

const GAMING_CURATED: &[CuratedPage] = &[CuratedPage {
    official: &[
        "steam",
        "lutris",
        "mangohud",
        "gamemode",
        "retroarch",
        "dolphin-emu",
        "wine",
        "winetricks",
        "goverlay",
        "openrgb",
    ],
    aur: &[
        "heroic-games-launcher-bin",
        "bottles",
        "protonup-qt",
        "prismlauncher",
        "rpcs3-bin",
        "pcsx2-latest-bin",
        "cemu",
    ],
}];

const MEDIA_CURATED: &[CuratedPage] = &[CuratedPage {
    official: &[
        "vlc",
        "obs-studio",
        "gimp",
        "blender",
        "inkscape",
        "krita",
        "kdenlive",
        "audacity",
        "mpv",
        "handbrake",
        "darktable",
        "rawtherapee",
        "shotcut",
        "haruna",
        "easyeffects",
        "yt-dlp",
    ],
    aur: &[
        "spotify",
        "figma-linux-bin",
        "aseprite",
        "stremio",
        "freetube-bin",
        "pinta",
    ],
}];

const CHAT_OFFICE_CURATED: &[CuratedPage] = &[CuratedPage {
    official: &[
        "discord",
        "telegram-desktop",
        "signal-desktop",
        "thunderbird",
        "obsidian",
        "libreoffice-fresh",
        "calibre",
        "okular",
        "foliate",
    ],
    aur: &[
        "slack-desktop",
        "onlyoffice-bin",
        "anki-bin",
        "zotero-bin",
        "logseq-desktop-bin",
        "notion-app-electron",
        "vesktop-bin",
    ],
}];

const UTILITIES_CURATED: &[CuratedPage] = &[CuratedPage {
    official: &[
        "bitwarden",
        "btop",
        "fastfetch",
        "gparted",
        "syncthing",
        "nextcloud-client",
        "rclone",
        "filezilla",
        "keepassxc",
        "flameshot",
        "bleachbit",
    ],
    aur: &[
        "localsend-bin",
        "timeshift",
        "paru",
        "yay",
        "ventoy-bin",
        "rustdesk-bin",
    ],
}];

fn curated_pages_for(category: Category) -> &'static [CuratedPage] {
    match category {
        Category::All => ALL_CURATED,
        Category::Browsers => BROWSERS_CURATED,
        Category::Development => DEV_CURATED,
        Category::Gaming => GAMING_CURATED,
        Category::Media => MEDIA_CURATED,
        Category::ChatOffice => CHAT_OFFICE_CURATED,
        Category::Utilities => UTILITIES_CURATED,
    }
}

fn topics_for(category: Category) -> &'static [&'static str] {
    match category {
        Category::All => &[
            "browser", "editor", "terminal", "player", "music", "video", "notes", "chat", "game",
            "monitor", "paint", "pdf", "sync", "cloud", "wayland", "theme", "font", "rust",
            "network", "security",
        ],
        Category::Browsers => &["browser", "firefox", "chromium", "web"],
        Category::Development => &["editor", "terminal", "ide", "git", "rust", "debugger"],
        Category::Gaming => &["game", "emulator", "steam", "proton", "gaming", "vulkan"],
        Category::Media => &["video", "music", "audio", "player", "photo", "paint"],
        Category::ChatOffice => &["chat", "mail", "notes", "office", "pdf", "messenger"],
        Category::Utilities => &[
            "monitor",
            "backup",
            "sync",
            "cloud",
            "security",
            "clipboard",
            "wayland",
        ],
    }
}

pub fn topic_for_page(category: Category, page: usize) -> Option<&'static str> {
    let curated = curated_pages_for(category);
    let dynamic_idx = page.checked_sub(curated.len())?;
    topics_for(category).get(dynamic_idx).copied()
}

pub fn has_more_pages(category: Category, page: usize) -> bool {
    page < curated_pages_for(category).len() + topics_for(category).len()
}

pub fn deduplicate_packages(
    incoming: Vec<PackageSummary>,
    seen: &HashSet<String>,
) -> Vec<PackageSummary> {
    let mut local_seen = HashSet::new();
    incoming
        .into_iter()
        .filter(|pkg| !seen.contains(&pkg.name) && local_seen.insert(pkg.name.clone()))
        .collect()
}

pub async fn load_featured_page(
    aur: &AurClient,
    filter: SourceFilter,
    category: Category,
    page: usize,
    seen: &HashSet<String>,
) -> (Vec<PackageSummary>, Option<String>, bool) {
    let installed_map = pacman::installed_versions_map().await.unwrap_or_default();
    let has_more = has_more_pages(category, page + 1);
    let curated_pages = curated_pages_for(category);

    let (official_res, aur_res) = if let Some(curated) = curated_pages.get(page) {
        tokio::join!(
            async {
                if matches!(filter, SourceFilter::All | SourceFilter::Official) {
                    pacman::get_official_summaries_by_names(curated.official, &installed_map).await
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                if matches!(filter, SourceFilter::All | SourceFilter::Aur) {
                    aur.get_aur_summaries_by_names(curated.aur, &installed_map)
                        .await
                } else {
                    Ok(Vec::new())
                }
            }
        )
    } else if let Some(topic) = topic_for_page(category, page) {
        tokio::join!(
            async {
                if matches!(filter, SourceFilter::All | SourceFilter::Official) {
                    pacman::search_official(topic)
                        .await
                        .map(|v| v.into_iter().take(15).collect())
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                if matches!(filter, SourceFilter::All | SourceFilter::Aur) {
                    aur.search_aur(topic, &installed_map)
                        .await
                        .map(|v| v.into_iter().take(15).collect())
                } else {
                    Ok(Vec::new())
                }
            }
        )
    } else {
        return (Vec::new(), None, false);
    };

    let mut combined = Vec::new();
    let mut warning = None;

    match aur_res {
        Ok(pkgs) => combined.extend(pkgs),
        Err(e) => warning = Some(format!("AUR discovery unavailable: {e}")),
    }
    match official_res {
        Ok(pkgs) => combined.extend(pkgs),
        Err(e) => {
            let msg = format!("Official discovery error: {e}");
            warning = Some(match warning {
                Some(prev) => format!("{prev}; {msg}"),
                None => msg,
            });
        }
    }

    let unique = deduplicate_packages(combined, seen);
    (unique, warning, has_more)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PackageSource;

    fn dummy_pkg(name: &str) -> PackageSummary {
        PackageSummary {
            name: name.into(),
            version: "1.0-1".into(),
            description: "desc".into(),
            source: PackageSource::Aur,
            installed: false,
            installed_version: None,
            votes: None,
            popularity: None,
            out_of_date: None,
        }
    }

    #[test]
    fn test_topic_for_page_transitions_after_curated_pages() {
        assert_eq!(topic_for_page(Category::All, 0), None);
        assert_eq!(topic_for_page(Category::All, ALL_CURATED.len()), Some("browser"));
        assert_eq!(topic_for_page(Category::Gaming, 0), None);
        assert_eq!(topic_for_page(Category::Gaming, 1), Some("game"));
        assert!(has_more_pages(Category::Gaming, 1));
    }

    #[test]
    fn test_deduplicate_packages_filters_seen_and_duplicates() {
        let mut seen = HashSet::new();
        seen.insert("firefox".to_string());
        let incoming = vec![
            dummy_pkg("firefox"),
            dummy_pkg("vlc"),
            dummy_pkg("vlc"),
            dummy_pkg("gimp"),
        ];
        let result = deduplicate_packages(incoming, &seen);
        let names: Vec<&str> = result.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["vlc", "gimp"]);
    }
}
