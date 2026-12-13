//! Port de src/data/changelog.js (→ data/changelog.json) et src/data/logiciels.js (→ data/logiciel.json + calcul des versions)
use crate::format::fmt_release_date;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

pub const REPO: &str = "https://github.com/Ridyx89/Skript-Draft";
pub const DB_APP_SLUG: &str = "skript-draft";

#[derive(Clone, Debug, Deserialize)]
pub struct RawSection { pub kind: String, #[serde(default)] pub items: Vec<String> }
#[derive(Clone, Debug, Deserialize)]
pub struct RawEntry {
    pub version: String,
    pub date: String,
    pub title: String,
    #[serde(default)] pub sections: Option<Vec<RawSection>>,
    #[serde(default)] pub items: Option<Vec<String>>,
}
#[derive(Deserialize)]
struct RawFile { app_version: String, changelog: Vec<RawEntry> }

static RAW: Lazy<RawFile> = Lazy::new(|| serde_json::from_str(include_str!("../data/changelog.json")).expect("data/changelog.json"));
pub fn app_version() -> &'static str { &RAW.app_version }
pub fn changelog() -> &'static [RawEntry] { &RAW.changelog }

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Section { pub kind: String, pub label: String, pub items: Vec<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileRef { pub url: String, pub nom: String }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub version: String,
    pub nom: String,
    pub date: String,
    pub titre: String,
    pub sections: Vec<Section>,
    pub release_url: Option<String>,
    pub setup: FileRef,
    pub portable: Option<FileRef>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Block { pub titre: String, pub contenu: String, #[serde(default)] pub points: Option<Vec<String>> }
#[derive(Clone, Debug, Deserialize)]
pub struct Logiciel {
    pub slug: String, pub nom: String, pub slogan: String, pub description: String,
    pub plateformes: Vec<String>, pub architecture: String,
    #[serde(rename = "githubUrl")] pub github_url: String,
    #[serde(rename = "releasesUrl")] pub releases_url: String,
    #[serde(rename = "issuesUrl")] pub issues_url: String,
    pub presentation: Vec<Block>,
    #[serde(skip)] pub versions: Vec<Version>,
}

const KINDS: [(&str, &str); 3] = [("new", "Nouveautés"), ("changed", "Modifications"), ("fixed", "Corrections")];

fn edition(v: &str) -> (&'static str, &'static str, &'static str) {
    match v {
        "1.3.1" => ("Skript Draft", "SkriptDraft", "skriptdraft-v1.3.1"),
        "1.3.0" => ("Skript Draft", "SkriptDraft", "skriptdraft-v1.3.0"),
        "1.2.1" => ("Skript", "Skript", "skript-v1.2.1"),
        "1.2.0" => ("Skript", "Skript", "skript-v1.2.0"),
        "1.1.0" => ("Seyes", "Seyes", "seyes-v1.1.0"),
        _ => ("Seyes", "Seyes", "seyes-1.0.0"),
    }
}

fn upper_first(t: &str) -> String {
    let mut c = t.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// /^Corrections\s*:\s*/ → reste de la ligne
fn strip_corrections(t: &str) -> Option<String> {
    let rest = t.strip_prefix("Corrections")?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix(':')?;
    Some(rest.trim_start().to_string())
}

fn sections_of(e: &RawEntry) -> Vec<Section> {
    let found: Vec<Section> = if let Some(secs) = &e.sections {
        KINDS.iter().map(|(k, l)| Section {
            kind: k.to_string(), label: l.to_string(),
            items: secs.iter().find(|s| s.kind == *k).map(|s| s.items.clone()).unwrap_or_default(),
        }).collect()
    } else {
        let items = e.items.clone().unwrap_or_default();
        let fix_line = items.iter().find(|t| strip_corrections(t).is_some()).cloned();
        let fixed: Vec<String> = match &fix_line {
            Some(l) => strip_corrections(l).unwrap().split(", ").map(upper_first).collect(),
            None => vec![],
        };
        vec![
            Section { kind: "new".into(), label: "Nouveautés".into(), items: items.iter().filter(|t| Some(*t) != fix_line.as_ref()).cloned().collect() },
            Section { kind: "fixed".into(), label: "Corrections".into(), items: fixed },
        ]
    };
    found.into_iter().filter(|s| !s.items.is_empty()).collect()
}

fn build_versions() -> Vec<Version> {
    changelog().iter().map(|e| {
        let (nom, prefix, tag) = edition(&e.version);
        let file = |t: &str| format!("{REPO}/releases/download/{tag}/{prefix}-{t}-{}.exe", e.version);
        let mut p = e.date.split('-').map(|x| x.parse::<i64>().unwrap_or(0));
        let (y, m, d) = (p.next().unwrap_or(0), p.next().unwrap_or(1), p.next().unwrap_or(0));
        Version {
            version: e.version.clone(), nom: nom.into(),
            date: fmt_release_date(d as u32, m as u32, y as i32),
            titre: e.title.clone(), sections: sections_of(e),
            release_url: Some(format!("{REPO}/releases/tag/{tag}")),
            setup: FileRef { url: file("Setup"), nom: format!("{prefix}-Setup-{}.exe", e.version) },
            portable: Some(FileRef { url: file("Portable"), nom: format!("{prefix}-Portable-{}.exe", e.version) }),
        }
    }).collect()
}

static LOGICIEL: Lazy<Logiciel> = Lazy::new(|| {
    let mut l: Logiciel = serde_json::from_str(include_str!("../data/logiciel.json")).expect("data/logiciel.json");
    l.versions = build_versions();
    l
});

pub fn get_all_logiciels() -> Vec<&'static Logiciel> { vec![&LOGICIEL] }
pub fn get_logiciel_by_slug(slug: &str) -> Option<&'static Logiciel> {
    if slug.is_empty() { return None; }
    if slug.to_lowercase() == LOGICIEL.slug { Some(&LOGICIEL) } else { None }
}

/// « La version 1.3.1 apporte 10 nouveautés, 14 modifications et 5 corrections. »
pub fn describe_version(v: &Version) -> String {
    let n = |k: &str| v.sections.iter().find(|s| s.kind == k).map(|s| s.items.len()).unwrap_or(0);
    let plur = |k: &str, one: &str, many: &str| { let c = n(k); if c > 0 { Some(format!("{c} {}", if c > 1 { many } else { one })) } else { None } };
    let parts: Vec<String> = [plur("new", "nouveauté", "nouveautés"), plur("changed", "modification", "modifications"), plur("fixed", "correction", "corrections")].into_iter().flatten().collect();
    let list = if parts.len() > 1 { format!("{} et {}", parts[..parts.len() - 1].join(", "), parts[parts.len() - 1]) } else { parts.first().cloned().unwrap_or_else(|| "undefined".into()) };
    format!("La version {} apporte {}.", v.version, list)
}
