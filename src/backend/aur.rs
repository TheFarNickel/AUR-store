use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use crate::model::{PackageDetail, PackageSource, PackageSummary, StoreError, UpdateItem};

const AUR_RPC_BASE: &str = "https://aur.archlinux.org/rpc/v5";
const AUR_CGIT_PKGBUILD: &str = "https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h=";

#[derive(Debug, Deserialize)]
struct AurRpcEnvelope {
    #[serde(rename = "type")]
    response_type: String,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    results: Vec<AurPackageDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AurPackageDto {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "PackageBase", default)]
    pub package_base: String,
    #[serde(rename = "Version", default)]
    pub version: String,
    #[serde(rename = "Description", default)]
    pub description: Option<String>,
    #[serde(rename = "URL", default)]
    pub url: Option<String>,
    #[serde(rename = "NumVotes", default)]
    pub num_votes: u32,
    #[serde(rename = "Popularity", default)]
    pub popularity: f64,
    #[serde(rename = "OutOfDate", default)]
    pub out_of_date: Option<i64>,
    #[serde(rename = "Maintainer", default)]
    pub maintainer: Option<String>,
    #[serde(rename = "License", default)]
    pub license: Vec<String>,
    #[serde(rename = "Depends", default)]
    pub depends: Vec<String>,
    #[serde(rename = "MakeDepends", default)]
    pub make_depends: Vec<String>,
    #[serde(rename = "OptDepends", default)]
    pub opt_depends: Vec<String>,
}

pub fn build_search_url(query: &str) -> Option<String> {
    let trimmed = query.trim();
    if trimmed.chars().count() < 2 {
        return None;
    }
    Some(format!(
        "{AUR_RPC_BASE}/search/{}",
        urlencoding::encode(trimmed)
    ))
}

pub fn parse_aur_rpc_response(json: &str) -> Result<Vec<AurPackageDto>, StoreError> {
    let env: AurRpcEnvelope = serde_json::from_str(json)?;
    if env.response_type == "error" {
        return Err(StoreError::AurRpc(
            env.error.unwrap_or_else(|| "Unknown AUR RPC error".into()),
        ));
    }
    Ok(env.results)
}

pub fn dtos_to_summaries(
    mut dtos: Vec<AurPackageDto>,
    installed_map: &HashMap<String, String>,
) -> Vec<PackageSummary> {
    dtos.sort_by(|a, b| {
        b.popularity
            .partial_cmp(&a.popularity)
            .unwrap_or(Ordering::Equal)
            .then_with(|| b.num_votes.cmp(&a.num_votes))
            .then_with(|| a.name.cmp(&b.name))
    });

    dtos.into_iter()
        .map(|dto| dto_to_summary(&dto, installed_map))
        .collect()
}

fn dto_to_summary(
    dto: &AurPackageDto,
    installed_map: &HashMap<String, String>,
) -> PackageSummary {
    let installed_version = installed_map.get(&dto.name).cloned();
    PackageSummary {
        name: dto.name.clone(),
        version: dto.version.clone(),
        description: dto.description.clone().unwrap_or_default(),
        source: PackageSource::Aur,
        installed: installed_version.is_some(),
        installed_version,
        votes: Some(dto.num_votes),
        popularity: Some(dto.popularity),
        out_of_date: dto.out_of_date,
    }
}

fn dto_to_detail(dto: AurPackageDto, installed_map: &HashMap<String, String>) -> PackageDetail {
    let summary = dto_to_summary(&dto, installed_map);
    let package_base = if dto.package_base.is_empty() {
        Some(dto.name.clone())
    } else {
        Some(dto.package_base)
    };
    PackageDetail {
        summary,
        package_base,
        url: dto.url,
        maintainer: dto.maintainer,
        licenses: dto.license,
        depends: dto.depends,
        make_depends: dto.make_depends,
        opt_depends: dto.opt_depends,
        installed_size: None,
        download_size: None,
    }
}

async fn is_remote_newer(local: &str, remote: &str) -> bool {
    if local == remote {
        return false;
    }
    match Command::new("vercmp").args([local, remote]).output().await {
        Ok(out) if out.status.success() => {
            String::from_utf8_lossy(&out.stdout).trim() == "-1"
        }
        _ => false,
    }
}

#[derive(Clone)]
pub struct AurClient {
    http: reqwest::Client,
}

impl AurClient {
    pub fn new() -> Result<Self, StoreError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("aur-store/0.1")
            .build()?;
        Ok(Self { http })
    }

    pub async fn search_aur(
        &self,
        query: &str,
        installed_map: &HashMap<String, String>,
    ) -> Result<Vec<PackageSummary>, StoreError> {
        let Some(url) = build_search_url(query) else {
            return Ok(Vec::new());
        };
        let body = self.http.get(url).send().await?.error_for_status()?.text().await?;
        let dtos = parse_aur_rpc_response(&body)?;
        Ok(dtos_to_summaries(dtos, installed_map))
    }

    pub async fn get_aur_detail(
        &self,
        name: &str,
        installed_map: &HashMap<String, String>,
    ) -> Result<PackageDetail, StoreError> {
        let url = format!("{AUR_RPC_BASE}/info?arg[]={}", urlencoding::encode(name));
        let body = self.http.get(url).send().await?.error_for_status()?.text().await?;
        let mut dtos = parse_aur_rpc_response(&body)?;
        let dto = dtos
            .drain(..)
            .next()
            .ok_or_else(|| StoreError::NotFound(name.to_string()))?;
        Ok(dto_to_detail(dto, installed_map))
    }

    pub async fn get_aur_summaries_by_names(
        &self,
        names: &[&str],
        installed_map: &HashMap<String, String>,
    ) -> Result<Vec<PackageSummary>, StoreError> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let mut url = format!("{AUR_RPC_BASE}/info?");
        for (idx, name) in names.iter().enumerate() {
            if idx > 0 {
                url.push('&');
            }
            url.push_str("arg[]=");
            url.push_str(&urlencoding::encode(name));
        }
        let body = self.http.get(url).send().await?.error_for_status()?.text().await?;
        let dtos = parse_aur_rpc_response(&body)?;
        Ok(dtos_to_summaries(dtos, installed_map))
    }

    pub async fn check_aur_updates(
        &self,
        foreign_pkgs: &[(String, String)],
    ) -> Result<Vec<UpdateItem>, StoreError> {
        if foreign_pkgs.is_empty() {
            return Ok(Vec::new());
        }

        let local_map: HashMap<&str, &str> = foreign_pkgs
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();

        let mut updates = Vec::new();
        for chunk in foreign_pkgs.chunks(100) {
            let mut url = format!("{AUR_RPC_BASE}/info?");
            for (idx, (name, _)) in chunk.iter().enumerate() {
                if idx > 0 {
                    url.push('&');
                }
                url.push_str("arg[]=");
                url.push_str(&urlencoding::encode(name));
            }

            let body = self.http.get(url).send().await?.error_for_status()?.text().await?;
            let dtos = parse_aur_rpc_response(&body)?;

            for dto in dtos {
                if let Some(&local_ver) = local_map.get(dto.name.as_str()) {
                    if is_remote_newer(local_ver, &dto.version).await {
                        updates.push(UpdateItem {
                            name: dto.name,
                            old_version: local_ver.to_string(),
                            new_version: dto.version,
                            source: PackageSource::Aur,
                        });
                    }
                }
            }
        }

        updates.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(updates)
    }

    pub async fn fetch_pkgbuild(&self, package_base: &str) -> Result<String, StoreError> {
        let url = format!("{AUR_CGIT_PKGBUILD}{}", urlencoding::encode(package_base));
        let body = self.http.get(url).send().await?.error_for_status()?.text().await?;
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_build_search_url_skips_short_and_encodes_special_chars() {
        assert_eq!(build_search_url(""), None);
        assert_eq!(build_search_url("a"), None);
        assert_eq!(build_search_url(" a "), None);
        assert_eq!(
            build_search_url("c++ test"),
            Some("https://aur.archlinux.org/rpc/v5/search/c%2B%2B%20test".to_string())
        );
    }

    #[test]
    fn test_parse_aur_rpc_search_and_detail_json() {
        let json = r#"{
            "resultcount": 1,
            "type": "multiinfo",
            "version": 5,
            "results": [
                {
                    "Name": "zen-browser-bin",
                    "PackageBase": "zen-browser-bin",
                    "Version": "1.7.6b-1",
                    "Description": "Performance oriented Firefox-based browser",
                    "URL": "https://zen-browser.app",
                    "NumVotes": 412,
                    "Popularity": 18.42,
                    "OutOfDate": 1738000000,
                    "Maintainer": "zen-maintainer",
                    "License": ["MPL-2.0"],
                    "Depends": ["gtk3", "alsa-lib", "nss"],
                    "MakeDepends": ["unzip"],
                    "OptDepends": ["ffmpeg: media playback"]
                }
            ]
        }"#;

        let dtos = parse_aur_rpc_response(json).expect("should parse AUR JSON");
        assert_eq!(dtos.len(), 1);
        let dto = &dtos[0];
        assert_eq!(dto.name, "zen-browser-bin");
        assert_eq!(dto.package_base, "zen-browser-bin");
        assert_eq!(dto.num_votes, 412);
        assert_eq!(dto.out_of_date, Some(1738000000));
        assert_eq!(dto.depends, vec!["gtk3", "alsa-lib", "nss"]);
    }

    #[test]
    fn test_parse_aur_rpc_error_response() {
        let json = r#"{"type":"error","version":5,"resultcount":0,"results":[],"error":"Too many package results."}"#;
        let err = parse_aur_rpc_response(json).expect_err("should return AurRpc error");
        assert!(matches!(err, crate::model::StoreError::AurRpc(msg) if msg.contains("Too many")));
    }

    #[test]
    fn test_aur_summary_sorts_by_popularity_and_marks_installed() {
        let json = r#"{
            "resultcount": 2,
            "type": "search",
            "version": 5,
            "results": [
                {
                    "Name": "low-pop",
                    "PackageBase": "low-pop",
                    "Version": "1.0-1",
                    "Description": "Low",
                    "NumVotes": 2,
                    "Popularity": 0.5
                },
                {
                    "Name": "high-pop",
                    "PackageBase": "high-pop",
                    "Version": "2.0-1",
                    "Description": "High",
                    "NumVotes": 100,
                    "Popularity": 12.3
                }
            ]
        }"#;
        let dtos = parse_aur_rpc_response(json).unwrap();
        let mut installed = HashMap::new();
        installed.insert("high-pop".to_string(), "1.9-1".to_string());

        let summaries = dtos_to_summaries(dtos, &installed);
        assert_eq!(summaries[0].name, "high-pop");
        assert!(summaries[0].installed);
        assert_eq!(summaries[0].installed_version.as_deref(), Some("1.9-1"));
        assert_eq!(summaries[1].name, "low-pop");
        assert!(!summaries[1].installed);
    }
}
