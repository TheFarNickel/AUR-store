use std::collections::{HashMap, HashSet};
use tokio::process::Command;

use crate::model::{
    InstalledFilter, PackageDetail, PackageSource, PackageSummary, StoreError, UpdateItem,
};

async fn run_pacman(args: &[&str], allow_empty_exit1: bool) -> Result<String, StoreError> {
    let output = Command::new("pacman")
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .await?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(stdout);
    }

    if allow_empty_exit1 && output.status.code() == Some(1) && stdout.trim().is_empty() {
        return Ok(String::new());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(StoreError::Command {
        cmd: format!("pacman {}", args.join(" ")),
        message: if stderr.is_empty() {
            format!("exited with status {}", output.status)
        } else {
            stderr
        },
    })
}

pub fn parse_search_output(stdout: &str) -> Vec<PackageSummary> {
    let mut results = Vec::new();
    let mut lines = stdout.lines().peekable();

    while let Some(header) = lines.next() {
        if header.trim().is_empty() || header.starts_with(' ') || header.starts_with('\t') {
            continue;
        }

        let Some((repo_and_name, rest)) = header.split_once(' ') else {
            continue;
        };
        let Some((repo, name)) = repo_and_name.split_once('/') else {
            continue;
        };

        let rest_trimmed = rest.trim_start();
        let mut tokens = rest_trimmed.split_whitespace();
        let Some(version) = tokens.next() else {
            continue;
        };

        let remainder = rest_trimmed[version.len()..].trim();
        let (installed, installed_version) = if let Some(start) = remainder.find("[installed") {
            let bracket = &remainder[start..];
            if let Some(end) = bracket.find(']') {
                let inner = &bracket[1..end];
                if let Some(ver) = inner.strip_prefix("installed:") {
                    (true, Some(ver.trim().to_string()))
                } else {
                    (true, Some(version.to_string()))
                }
            } else {
                (true, Some(version.to_string()))
            }
        } else if repo == "local" {
            (true, Some(version.to_string()))
        } else {
            (false, None)
        };

        let mut desc_lines = Vec::new();
        while let Some(next_line) = lines.peek() {
            if next_line.starts_with(' ') || next_line.starts_with('\t') {
                desc_lines.push(next_line.trim());
                lines.next();
            } else {
                break;
            }
        }

        let source = if repo == "local" {
            PackageSource::Official("local".to_string())
        } else {
            PackageSource::Official(repo.to_string())
        };

        results.push(PackageSummary {
            name: name.to_string(),
            version: version.to_string(),
            description: desc_lines.join(" "),
            source,
            installed,
            installed_version,
            votes: None,
            popularity: None,
            out_of_date: None,
        });
    }

    results
}

pub fn parse_info_output(stdout: &str, installed: bool) -> Option<PackageDetail> {
    let mut fields: HashMap<String, Vec<String>> = HashMap::new();
    let mut current_key: Option<String> = None;

    for line in stdout.lines() {
        if line.trim().is_empty() {
            if !fields.is_empty() {
                break;
            }
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(ref key) = current_key {
                if let Some(vals) = fields.get_mut(key) {
                    vals.push(line.trim().to_string());
                }
            }
            continue;
        }

        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            fields.entry(key.clone()).or_default().push(val);
            current_key = Some(key);
        }
    }

    let first_val = |key: &str| -> Option<String> {
        let v = fields.get(key)?.first()?.trim();
        if v.is_empty() || v == "None" {
            None
        } else {
            Some(v.to_string())
        }
    };

    let split_list = |key: &str| -> Vec<String> {
        fields
            .get(key)
            .map(|lines| {
                lines
                    .iter()
                    .flat_map(|l| l.split_whitespace())
                    .filter(|s| !s.is_empty() && *s != "None")
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default()
    };

    let opt_deps = fields
        .get("Optional Deps")
        .map(|lines| {
            lines
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty() && *l != "None")
                .map(|l| l.to_string())
                .collect()
        })
        .unwrap_or_default();

    let name = first_val("Name")?;
    let version = first_val("Version").unwrap_or_default();
    let description = fields
        .get("Description")
        .map(|lines| lines.join(" "))
        .unwrap_or_default();
    let repo = first_val("Repository").unwrap_or_else(|| "local".to_string());

    let summary = PackageSummary {
        name,
        version: version.clone(),
        description,
        source: PackageSource::Official(repo),
        installed,
        installed_version: if installed { Some(version) } else { None },
        votes: None,
        popularity: None,
        out_of_date: None,
    };

    Some(PackageDetail {
        summary,
        package_base: first_val("Base"),
        url: first_val("URL"),
        maintainer: first_val("Packager"),
        licenses: split_list("Licenses"),
        depends: split_list("Depends On"),
        make_depends: Vec::new(),
        opt_depends: opt_deps,
        installed_size: first_val("Installed Size"),
        download_size: first_val("Download Size"),
    })
}

pub fn parse_updates_output(stdout: &str) -> Vec<UpdateItem> {
    stdout
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.contains("[ignored]") {
                return None;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 4 && parts[2] == "->" {
                Some(UpdateItem {
                    name: parts[0].to_string(),
                    old_version: parts[1].to_string(),
                    new_version: parts[3].to_string(),
                    source: PackageSource::Official("official".to_string()),
                })
            } else {
                None
            }
        })
        .collect()
}

pub fn parse_installed_map(stdout: &str) -> HashMap<String, String> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next()?.to_string();
            let version = parts.next()?.to_string();
            Some((name, version))
        })
        .collect()
}

pub fn escape_posix_ere(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len());
    for ch in query.chars() {
        if matches!(
            ch,
            '.' | '^' | '$' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' | '|'
        ) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

pub async fn search_official(query: &str) -> Result<Vec<PackageSummary>, StoreError> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let escaped = escape_posix_ere(q);
    let out = run_pacman(&["-Ss", "--", &escaped], true).await?;
    Ok(parse_search_output(&out))
}

pub async fn installed_versions_map() -> Result<HashMap<String, String>, StoreError> {
    let out = run_pacman(&["-Q"], true).await?;
    Ok(parse_installed_map(&out))
}

pub async fn list_foreign_versions() -> Result<Vec<(String, String)>, StoreError> {
    let out = run_pacman(&["-Qm"], true).await?;
    Ok(parse_installed_map(&out).into_iter().collect())
}

pub async fn list_installed(filter: InstalledFilter) -> Result<Vec<PackageSummary>, StoreError> {
    let (all_qs, foreign_out, explicit_out) = tokio::try_join!(
        run_pacman(&["-Qs"], true),
        run_pacman(&["-Qm"], true),
        async {
            if filter == InstalledFilter::Explicit {
                run_pacman(&["-Qe"], true).await
            } else {
                Ok(String::new())
            }
        }
    )?;

    let foreign_set: HashSet<String> = parse_installed_map(&foreign_out).into_keys().collect();
    let explicit_set: HashSet<String> = parse_installed_map(&explicit_out).into_keys().collect();

    let mut pkgs = parse_search_output(&all_qs);
    for pkg in &mut pkgs {
        pkg.installed = true;
        pkg.installed_version = Some(pkg.version.clone());
        if foreign_set.contains(&pkg.name) {
            pkg.source = PackageSource::Aur;
        }
    }

    let filtered = match filter {
        InstalledFilter::All => pkgs,
        InstalledFilter::Explicit => pkgs
            .into_iter()
            .filter(|p| explicit_set.contains(&p.name))
            .collect(),
        InstalledFilter::Foreign => pkgs
            .into_iter()
            .filter(|p| foreign_set.contains(&p.name))
            .collect(),
    };

    Ok(filtered)
}

pub async fn get_official_detail(name: &str, installed: bool) -> Result<PackageDetail, StoreError> {
    let flag = if installed { "-Qi" } else { "-Si" };
    let out = run_pacman(&[flag, "--", name], false).await?;
    parse_info_output(&out, installed).ok_or_else(|| StoreError::NotFound(name.to_string()))
}

pub fn parse_multi_info_summaries(
    stdout: &str,
    installed_map: &HashMap<String, String>,
) -> Vec<PackageSummary> {
    let mut results = Vec::new();
    for block in stdout.split("\n\n") {
        if block.trim().is_empty() {
            continue;
        }
        if let Some(mut detail) = parse_info_output(block, false) {
            if let Some(iv) = installed_map.get(&detail.summary.name) {
                detail.summary.installed = true;
                detail.summary.installed_version = Some(iv.clone());
            }
            results.push(detail.summary);
        }
    }
    results
}

pub async fn get_official_summaries_by_names(
    names: &[&str],
    installed_map: &HashMap<String, String>,
) -> Result<Vec<PackageSummary>, StoreError> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["-Si", "--"];
    args.extend_from_slice(names);
    let output = Command::new("pacman")
        .env("LC_ALL", "C")
        .args(&args)
        .output()
        .await?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_multi_info_summaries(&stdout, installed_map))
}

pub async fn check_official_updates() -> Result<Vec<UpdateItem>, StoreError> {
    let out = run_pacman(&["-Qu"], true).await?;
    Ok(parse_updates_output(&out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PackageSource;

    #[test]
    fn test_parse_search_output_handles_installed_and_version_mismatch() {
        let sample = "\
extra/firefox 135.0-1 [installed]
    Fast, Private & Safe Web Browser
core/linux 6.13.1-1 [installed: 6.12.9-1]
    The Linux kernel and modules
extra/chromium 133.0-1
    A web browser built for speed, simplicity, and security
";
        let pkgs = parse_search_output(sample);
        assert_eq!(pkgs.len(), 3);

        assert_eq!(pkgs[0].name, "firefox");
        assert_eq!(pkgs[0].version, "135.0-1");
        assert_eq!(pkgs[0].source, PackageSource::Official("extra".into()));
        assert!(pkgs[0].installed);
        assert_eq!(pkgs[0].installed_version.as_deref(), Some("135.0-1"));
        assert_eq!(pkgs[0].description, "Fast, Private & Safe Web Browser");

        assert_eq!(pkgs[1].name, "linux");
        assert_eq!(pkgs[1].version, "6.13.1-1");
        assert!(pkgs[1].installed);
        assert_eq!(pkgs[1].installed_version.as_deref(), Some("6.12.9-1"));

        assert_eq!(pkgs[2].name, "chromium");
        assert!(!pkgs[2].installed);
        assert_eq!(pkgs[2].installed_version, None);
    }

    #[test]
    fn test_parse_info_output_handles_multiline_optional_deps() {
        let sample = "\
Repository      : extra
Name            : firefox
Version         : 135.0-1
Description     : Fast, Private & Safe Web Browser
Architecture    : x86_64
URL             : https://www.mozilla.org/firefox/
Licenses        : MPL-2.0
Depends On      : dbus  gtk3  libxt  mime-types
Optional Deps   : ffmpeg: H264/AAC/MP3 decoding
                  hunspell-en_US: Spell checking, American English
                  libnotify: Notification integration
Download Size   : 68.42 MiB
Installed Size  : 245.10 MiB
Packager        : Jan Alexander Steffens (heftig) <heftig@archlinux.org>
";
        let detail = parse_info_output(sample, false).expect("should parse detail");
        assert_eq!(detail.summary.name, "firefox");
        assert_eq!(detail.summary.version, "135.0-1");
        assert_eq!(
            detail.summary.source,
            PackageSource::Official("extra".into())
        );
        assert_eq!(
            detail.url.as_deref(),
            Some("https://www.mozilla.org/firefox/")
        );
        assert_eq!(detail.licenses, vec!["MPL-2.0"]);
        assert_eq!(detail.depends, vec!["dbus", "gtk3", "libxt", "mime-types"]);
        assert_eq!(detail.opt_depends.len(), 3);
        assert_eq!(detail.opt_depends[0], "ffmpeg: H264/AAC/MP3 decoding");
        assert_eq!(
            detail.opt_depends[2],
            "libnotify: Notification integration"
        );
        assert_eq!(detail.download_size.as_deref(), Some("68.42 MiB"));
        assert_eq!(detail.installed_size.as_deref(), Some("245.10 MiB"));
        assert_eq!(
            detail.maintainer.as_deref(),
            Some("Jan Alexander Steffens (heftig) <heftig@archlinux.org>")
        );
    }

    #[test]
    fn test_parse_updates_output_and_empty() {
        let sample = "\
firefox 134.0-1 -> 135.0-1
linux 6.12.9-1 -> 6.13.1-1
";
        let updates = parse_updates_output(sample);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "firefox");
        assert_eq!(updates[0].old_version, "134.0-1");
        assert_eq!(updates[0].new_version, "135.0-1");
        assert_eq!(
            updates[0].source,
            PackageSource::Official("official".into())
        );

        assert!(parse_updates_output("").is_empty());
    }

    #[test]
    fn test_parse_installed_map() {
        let sample = "firefox 135.0-1\nzen-browser-bin 1.7.6b-1\n";
        let map = parse_installed_map(sample);
        assert_eq!(map.get("firefox").map(String::as_str), Some("135.0-1"));
        assert_eq!(
            map.get("zen-browser-bin").map(String::as_str),
            Some("1.7.6b-1")
        );
    }

    #[test]
    fn test_escape_posix_ere_escapes_metacharacters() {
        assert_eq!(escape_posix_ere("c++"), r"c\+\+");
        assert_eq!(escape_posix_ere("foo[1].bar?"), r"foo\[1\]\.bar\?");
        assert_eq!(escape_posix_ere("zen-browser"), "zen-browser");
    }

    #[test]
    fn test_parse_info_output_stops_at_first_block() {
        let sample = "\
Repository      : extra
Name            : foo
Version         : 1.0-1
Description     : First line
                  second line
Depends On      : bar

Repository      : multilib
Name            : foo
Version         : 1.0-1
Depends On      : baz
";
        let detail = parse_info_output(sample, false).expect("should parse first block");
        assert_eq!(detail.summary.source, PackageSource::Official("extra".into()));
        assert_eq!(detail.summary.description, "First line second line");
        assert_eq!(detail.depends, vec!["bar"]);
    }
}
