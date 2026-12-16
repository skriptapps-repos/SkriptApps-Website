//! Port de src/lib/screenshots.js : la liste des images est figée à la compilation (build.rs)
include!(concat!(env!("OUT_DIR"), "/shots.rs"));

#[derive(Clone, Debug)]
pub struct Shot { pub src: String, pub alt: String, pub caption: String }

fn is_img(f: &str) -> bool {
    let l = f.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".avif", ".gif"].iter().any(|e| l.ends_with(e))
}

fn label(file: &str) -> String {
    let stem = match file.rfind('.') { Some(i) if is_img(file) => &file[..i], _ => file };
    let t = stem.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['-', '_', '.', ' ']);
    let mut out = String::new();
    let mut last_sep = false;
    for c in t.chars() {
        if c == '-' || c == '_' { if !last_sep { out.push(' '); } last_sep = true; } else { out.push(c); last_sep = false; }
    }
    let t = out.trim();
    let mut ch = t.chars();
    match ch.next() { Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(), None => "Capture d’écran de Skript Draft".to_string() }
}

fn enc(s: &str) -> String { crate::format::enc(s) }

fn list(key: &str, url_base: &str) -> Vec<Shot> {
    SHOTS.iter().find(|(k, _)| *k == key).map(|(_, files)| {
        files.iter().map(|f| Shot { src: format!("{url_base}/{}", enc(f)), alt: label(f), caption: label(f) }).collect()
    }).unwrap_or_default()
}

pub fn get_screenshots(version: Option<&str>) -> Vec<Shot> {
    if let Some(v) = version.filter(|v| !v.is_empty()) {
        for sub in [v.to_string(), format!("v{v}")] {
            let found = list(&sub, &format!("/screenshots/{sub}"));
            if !found.is_empty() { return found; }
        }
    }
    list("", "/screenshots")
}

/// Images d'une application : `public/screenshots/<slug>/<kind>/` avec kind = « presentation » ou « derniere_version »
pub fn get_app_shots(slug: &str, kind: &str) -> Vec<Shot> {
    if slug.is_empty() || slug.contains('/') || slug.contains("..") { return vec![]; }
    list(&format!("{slug}/{kind}"), &format!("/screenshots/{slug}/{kind}"))
}

