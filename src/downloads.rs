//! Nombre de téléchargements par version, système et type, d'après les compteurs des « Releases » GitHub (site 4.9).
use crate::sb::{Dispatch, HTTP};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

/// Les six colonnes, dans l'ordre d'affichage.
pub const KINDS: [(&str, &str); 6] = [("Windows", "Setup"), ("Windows", "Portable"), ("macOS", "Setup"), ("macOS", "Portable"), ("Linux", "Setup"), ("Linux", "Portable")];

#[derive(Debug, Default, Clone)]
pub struct VersionLinks { pub app: String, pub version: String, pub channel: String, pub urls: [String; 6] }

#[derive(Debug, Default)]
pub struct Row { pub app: String, pub version: String, pub channel: String, pub counts: [Option<u64>; 6] }
impl Row {
    pub fn total(&self) -> u64 { self.counts.iter().flatten().sum() }
}

/// Fichier publié sur GitHub.
#[derive(Debug, Clone)]
pub struct Asset { pub url: String, pub name: String, pub tag: String, pub count: u64 }

pub fn key(url: &str) -> String {
    percent_encoding::percent_decode_str(url.split(['?', '#']).next().unwrap_or("")).decode_utf8_lossy().to_lowercase()
}

/// « https://github.com/proprio/depot/releases/… » → « proprio/depot »
pub fn repo_of(url: &str) -> Option<String> {
    let mut parts = url.strip_prefix("https://github.com/")?.split('/');
    let (owner, repo, section) = (parts.next()?, parts.next()?, parts.next()?);
    let safe = |s: &str| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (section == "releases" && safe(owner) && safe(repo)).then(|| format!("{owner}/{repo}"))
}

pub fn repos(versions: &[VersionLinks]) -> BTreeSet<String> {
    versions.iter().flat_map(|v| v.urls.iter()).filter_map(|u| repo_of(u)).collect()
}

/// Une ligne par version, et les fichiers GitHub qu'aucune version du site ne référence.
pub fn tally(versions: &[VersionLinks], assets: &[Asset]) -> (Vec<Row>, Vec<Asset>) {
    let by_url: HashMap<String, u64> = assets.iter().map(|a| (key(&a.url), a.count)).collect();
    let mut used = BTreeSet::new();
    let rows = versions.iter().map(|v| {
        let mut row = Row { app: v.app.clone(), version: v.version.clone(), channel: v.channel.clone(), ..Row::default() };
        for (i, url) in v.urls.iter().enumerate() {
            if url.is_empty() { continue; }
            let k = key(url);
            row.counts[i] = by_url.get(&k).copied();
            used.insert(k);
        }
        row
    }).collect();
    let others = assets.iter().filter(|a| !used.contains(&key(&a.url))).cloned().collect();
    (rows, others)
}

pub fn parse_releases(data: &Value) -> Vec<Asset> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    data.as_array().into_iter().flatten().flat_map(|r| {
        let tag = text(&r["tag_name"]);
        r["assets"].as_array().into_iter().flatten().map(move |a| Asset { url: text(&a["browser_download_url"]), name: text(&a["name"]), tag: tag.clone(), count: a["download_count"].as_u64().unwrap_or(0) })
    }).collect()
}

/// Lit les releases d'un dépôt. `GITHUB_TOKEN` (facultatif) relève la limite de 60 lectures par heure.
pub async fn fetch(repo: &str) -> Result<Vec<Asset>, String> {
    let mut out = Vec::new();
    for page in 1..=3 {
        let mut request = HTTP.get(format!("https://api.github.com/repos/{repo}/releases?per_page=100&page={page}"))
            .header("User-Agent", "skript-apps-site")
            .header("Accept", "application/vnd.github+json");
        if let Some(token) = crate::config::env("GITHUB_TOKEN").filter(|t| !t.is_empty()) { request = request.header("Authorization", format!("Bearer {token}")); }
        let reply = request.dispatch().await?;
        let status = reply.status().as_u16();
        if status == 403 || status == 429 { return Err("limite de lectures GitHub atteinte : réessaie plus tard ou ajoute le secret GITHUB_TOKEN".into()); }
        if status != 200 { return Err(format!("GitHub a répondu {status}")); }
        let data: Value = reply.json().await?;
        let count = data.as_array().map_or(0, |a| a.len());
        out.extend(parse_releases(&data));
        if count < 100 { break; }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compte_par_version_et_type() {
        let base = "https://github.com/o/r/releases/download/v1";
        let v = VersionLinks { app: "a".into(), version: "1".into(), channel: "stable".into(), urls: [format!("{base}/A-Setup-1.exe"), format!("{base}/A%20Portable.exe"), String::new(), String::new(), "https://exemple.fr/a.deb".into(), String::new()] };
        let data = serde_json::json!([{ "tag_name": "v1", "assets": [
            { "name": "A-Setup-1.exe", "browser_download_url": format!("{base}/A-Setup-1.exe"), "download_count": 7 },
            { "name": "A Portable.exe", "browser_download_url": format!("{base}/A%20Portable.exe"), "download_count": 3 },
            { "name": "x.zip", "browser_download_url": format!("{base}/x.zip"), "download_count": 1 } ] }]);
        let (rows, others) = tally(&[v.clone()], &parse_releases(&data));
        assert_eq!(rows[0].counts, [Some(7), Some(3), None, None, None, None]);
        assert_eq!(rows[0].total(), 10);
        assert_eq!(others.len(), 1);
        assert_eq!(repos(&[v]).into_iter().collect::<Vec<_>>(), vec!["o/r".to_string()]);
        assert_eq!(repo_of("https://exemple.fr/o/r/releases/x"), None);
    }
}
