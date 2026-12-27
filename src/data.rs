//! Port de src/data/changelog.js (→ data/changelog.json) et src/data/logiciels.js (→ data/apps.json (toutes les applications de la suite) + calcul des versions)
use crate::format::fmt_release_date;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

pub const REPO: &str = "https://github.com/Ridyx89/Skript-Draft";
/// Dépôt GitHub des exécutables (releases) de toutes les versions
pub const RELEASES_REPO: &str = "https://github.com/skriptapps-repos/SkriptDraft-Releases";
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
    /// liens Windows (setup obligatoire, portable)
    pub setup: FileRef,
    pub portable: Option<FileRef>,
    /// liens macOS et Linux (facultatifs)
    pub mac_setup: Option<FileRef>,
    pub mac_portable: Option<FileRef>,
    pub linux_setup: Option<FileRef>,
    pub linux_portable: Option<FileRef>,
}
impl Version {
    /// (système, setup, portable) pour chaque système qui a au moins un lien
    pub fn os_links(&self) -> Vec<(&'static str, Option<&FileRef>, Option<&FileRef>)> {
        let mut v = vec![];
        let w_setup = Some(&self.setup).filter(|f| !f.url.is_empty());
        let w_port = self.portable.as_ref().filter(|f| !f.url.is_empty());
        if w_setup.is_some() || w_port.is_some() { v.push(("Windows", w_setup, w_port)); }
        if self.mac_setup.is_some() || self.mac_portable.is_some() { v.push(("macOS", self.mac_setup.as_ref(), self.mac_portable.as_ref())); }
        if self.linux_setup.is_some() || self.linux_portable.is_some() { v.push(("Linux", self.linux_setup.as_ref(), self.linux_portable.as_ref())); }
        v
    }
    /// systèmes compatibles, déduits des liens fournis
    pub fn oses(&self) -> Vec<String> { self.os_links().iter().map(|x| x.0.to_string()).collect() }
}

/// Éléments de la configuration recommandée (clé, libellé) : modifiables un par un depuis le panel admin
pub const CFG_FIELDS: [(&str, &str); 6] = [
    ("cpu", "Processeur"), ("ram", "Mémoire vive"), ("gpu", "Carte graphique"),
    ("stockage", "Stockage"), ("reseau", "Réseau"), ("os", "Système"),
];

/// Les deux configurations d'une application, modifiables séparément
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CfgKind { Min, Rec }
impl CfgKind {
    pub const ALL: [CfgKind; 2] = [CfgKind::Min, CfgKind::Rec];
    pub fn code(self) -> &'static str { match self { CfgKind::Min => "min", CfgKind::Rec => "rec" } }
    pub fn from_code(v: &str) -> Option<CfgKind> { CfgKind::ALL.into_iter().find(|k| k.code() == v) }
    pub fn title(self) -> &'static str { match self { CfgKind::Min => "Configuration minimale", CfgKind::Rec => "Configuration recommandée" } }
    /// nom de l'élément dans la table `app_configs` (la recommandée garde les noms d'origine)
    pub fn field(self, key: &str) -> String { match self { CfgKind::Min => format!("min_{key}"), CfgKind::Rec => key.to_string() } }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Block { pub titre: String, pub contenu: String, #[serde(default)] pub points: Option<Vec<String>> }
/// Couleurs tirées de l'icône de l'application : `accent`/`accent2` pour l'interface, `fond` = dégradé exact de l'icône
#[derive(Clone, Debug, Deserialize)]
pub struct Couleurs { pub accent: String, pub accent2: String, pub fond: Vec<String> }

#[derive(Clone, Debug, Deserialize)]
pub struct Logiciel {
    pub slug: String, pub nom: String, pub slogan: String, pub description: String,
    /// nom court : « Draft », « Matrix »…
    #[serde(default)] pub court: String,
    /// extension de fichier : « .skdt »
    #[serde(default)] pub ext: String,
    /// fichier d'icône dans /icons/
    #[serde(default)] pub icone: String,
    /// identifiant de catégorie (voir CATEGORIES)
    #[serde(default)] pub categorie: String,
    /// logiciel que l'application remplace : « Word », « Excel »…
    #[serde(default)] pub equivalent: String,
    /// « disponible » (déjà codée) ou « prevue » (pas encore sortie)
    #[serde(default)] pub statut: String,
    pub couleurs: Couleurs,
    pub plateformes: Vec<String>,
    #[serde(default)] pub architecture: String,
    /// configuration recommandée par défaut : clés de CFG_FIELDS (cpu, ram, gpu, stockage, reseau, os)
    #[serde(default)] pub config: std::collections::HashMap<String, String>,
    /// configuration minimale par défaut (mêmes clés)
    #[serde(default)] pub config_min: std::collections::HashMap<String, String>,
    #[serde(rename = "githubUrl", default)] pub github_url: String,
    #[serde(rename = "releasesUrl", default)] pub releases_url: String,
    #[serde(rename = "issuesUrl", default)] pub issues_url: String,
    pub presentation: Vec<Block>,
    #[serde(skip)] pub versions: Vec<Version>,
}
impl Logiciel {
    pub fn icon_src(&self) -> String { format!("/icons/{}", if self.icone.is_empty() { "apps.svg" } else { self.icone.as_str() }) }
}

pub struct Categorie { pub id: &'static str, pub nom: &'static str, pub desc: &'static str }
pub const CATEGORIES: [Categorie; 5] = [
    Categorie { id: "ecrire", nom: "Écrire, calculer, présenter", desc: "La bureautique de la suite : traitement de texte, tableur, présentations et questionnaires." },
    Categorie { id: "organiser", nom: "Organiser et mémoriser", desc: "Tâches, calendrier, base de connaissances, révisions et messagerie." },
    Categorie { id: "creer", nom: "Dessiner et créer", desc: "Tableau blanc, retouche d’image, capture d’écran, audio et montage vidéo." },
    Categorie { id: "outils", nom: "Outils et développement", desc: "Éditeur de code, navigateur, explorateur de fichiers, coffre-fort de mots de passe, visionneuse PDF et transfert de fichiers en réseau local." },
    Categorie { id: "ia", nom: "Automatisation et IA", desc: "Automatisations entre applications, copilote IA et centre de commandement de la suite." },
];

const KINDS: [(&str, &str); 3] = [("new", "Nouveautés"), ("changed", "Modifications"), ("fixed", "Corrections")];

fn edition(v: &str) -> (&'static str, &'static str, &'static str) {
    match v {
        "1.4.1" => ("Skript Draft", "SkriptDraft", "skriptdraft-v1.4.1"),
        "1.4.0" => ("Skript Draft", "SkriptDraft", "skriptdraft-v1.4.0"),
        "1.3.1" => ("Skript Draft", "SkriptDraft", "skriptdraft-v1.3.1"),
        "1.3.0" => ("Skript Draft", "SkriptDraft", "skriptdraft-v1.3.0"),
        "1.2.1" => ("Skript", "Skript", "skript-v1.2.1"),
        "1.2.0" => ("Skript", "Skript", "skript-v1.2.0"),
        "1.1.0" => ("Seyes", "Seyes", "seyes-v1.1.0"),
        _ => ("Seyes", "Seyes", "seyes-v1.0.0"),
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
        let file = |t: &str| format!("{RELEASES_REPO}/releases/download/{tag}/{prefix}-{t}-{}.exe", e.version);
        let mut p = e.date.split('-').map(|x| x.parse::<i64>().unwrap_or(0));
        let (y, m, d) = (p.next().unwrap_or(0), p.next().unwrap_or(1), p.next().unwrap_or(0));
        Version {
            version: e.version.clone(), nom: nom.into(),
            date: fmt_release_date(d as u32, m as u32, y as i32),
            titre: e.title.clone(), sections: sections_of(e),
            release_url: Some(format!("{RELEASES_REPO}/releases/tag/{tag}")),
            setup: FileRef { url: file("Setup"), nom: format!("{prefix}-Setup-{}.exe", e.version) },
            portable: Some(FileRef { url: file("Portable"), nom: format!("{prefix}-Portable-{}.exe", e.version) }),
            mac_setup: None, mac_portable: None, linux_setup: None, linux_portable: None,
        }
    }).collect()
}

static APPS: Lazy<Vec<Logiciel>> = Lazy::new(|| {
    let mut v: Vec<Logiciel> = serde_json::from_str(include_str!("../data/apps.json")).expect("data/apps.json");
    // seul Skript Draft a des versions publiées dans le code ; les autres en reçoivent via les changelogs stables de la base
    for l in v.iter_mut() { if l.slug == DB_APP_SLUG { l.versions = build_versions(); } }
    v
});

pub fn get_all_logiciels() -> Vec<&'static Logiciel> { APPS.iter().collect() }
pub fn get_logiciel_by_slug(slug: &str) -> Option<&'static Logiciel> {
    if slug.is_empty() { return None; }
    let s = slug.to_lowercase();
    APPS.iter().find(|l| l.slug == s)
}
/// Applications d'une catégorie, dans l'ordre du fichier data/apps.json
pub fn apps_of(cat: &str) -> Vec<&'static Logiciel> { APPS.iter().filter(|l| l.categorie == cat).collect() }

/// « La version 1.3.1 apporte 10 nouveautés, 14 modifications et 5 corrections. »
pub fn describe_version(v: &Version) -> String {
    let n = |k: &str| v.sections.iter().find(|s| s.kind == k).map(|s| s.items.len()).unwrap_or(0);
    let plur = |k: &str, one: &str, many: &str| { let c = n(k); if c > 0 { Some(format!("{c} {}", if c > 1 { many } else { one })) } else { None } };
    let parts: Vec<String> = [plur("new", "nouveauté", "nouveautés"), plur("changed", "modification", "modifications"), plur("fixed", "correction", "corrections")].into_iter().flatten().collect();
    let list = if parts.len() > 1 { format!("{} et {}", parts[..parts.len() - 1].join(", "), parts[parts.len() - 1]) } else { parts.first().cloned().unwrap_or_else(|| "undefined".into()) };
    format!("La version {} apporte {}.", v.version, list)
}

/// Accord au pluriel : « application » / « applications » (singulier pour 0 et 1)
pub fn pl<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str { if n > 1 { many } else { one } }

/// Portée d'une actualité ou d'un sujet d'aide : « general », « site » ou le slug d'une application
pub fn valid_scope(s: &str) -> bool { s == "general" || s == "site" || get_logiciel_by_slug(s).is_some() }


