//! Statistiques dans le temps : relevé des compteurs GitHub et découpage en périodes (site 4.11).
use crate::config::{env, SUPABASE_URL};
use crate::downloads::{fetch, repos, Asset, VersionLinks, KINDS};
use crate::sb::{Dispatch, HTTP};
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Europe::Paris;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

const MONTHS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
const DAYS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];

/// Système et type d'un fichier que les versions du site ne référencent pas, d'après son nom.
fn guess(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.to_lowercase();
    let portable = n.contains("portable");
    if n.ends_with(".exe") || n.ends_with(".msi") { return Some(("Windows", if portable { "Portable" } else { "Setup" })); }
    if n.ends_with(".dmg") { return Some(("macOS", "Setup")); }
    if n.ends_with(".zip") && (n.contains("mac") || n.contains("darwin") || n.contains(".app")) { return Some(("macOS", "Portable")); }
    if n.ends_with(".deb") || n.ends_with(".rpm") { return Some(("Linux", "Setup")); }
    if n.ends_with(".appimage") { return Some(("Linux", "Portable")); }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item { pub url: String, pub repo: String, pub app: String, pub os: &'static str, pub kind: &'static str, pub count: u64 }

/// Range chaque fichier publié sous une application, un système et un type.
pub fn classify(versions: &[VersionLinks], assets: &[(String, Asset)]) -> Vec<Item> {
    let mut by_url: HashMap<String, (&str, usize)> = HashMap::new();
    let mut by_repo: HashMap<String, &str> = HashMap::new();
    for v in versions {
        for (i, url) in v.urls.iter().enumerate().filter(|(_, u)| !u.is_empty()) {
            by_url.insert(crate::downloads::key(url), (&v.app, i));
            if let Some(repo) = crate::downloads::repo_of(url) { by_repo.entry(repo).or_insert(&v.app); }
        }
    }
    let mut out: BTreeMap<String, Item> = BTreeMap::new();
    for (repo, a) in assets {
        let found = by_url.get(&crate::downloads::key(&a.url)).map(|(app, i)| (*app, KINDS[*i])).or_else(|| Some((*by_repo.get(repo)?, guess(&a.name)?)));
        if let Some((app, (os, kind))) = found {
            out.insert(a.url.clone(), Item { url: a.url.clone(), repo: repo.clone(), app: app.to_string(), os, kind, count: a.count });
        }
    }
    out.into_values().collect()
}

/// Lit tous les dépôts connus. Un dépôt illisible est simplement absent du relevé.
pub async fn read_assets(versions: &[VersionLinks]) -> (Vec<(String, Asset)>, Vec<String>) {
    let mut assets = Vec::new();
    let mut errors = Vec::new();
    for repo in repos(versions) {
        match fetch(&repo).await {
            Ok(list) => assets.extend(list.into_iter().map(|a| (repo.clone(), a))),
            Err(e) => errors.push(format!("{repo} : {e}")),
        }
    }
    (assets, errors)
}

fn service_key() -> Option<String> { env("SUPABASE_SERVICE_ROLE_KEY").filter(|k| !k.is_empty()) }

async fn db(method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let key = service_key().ok_or("secret SUPABASE_SERVICE_ROLE_KEY manquant")?;
    let mut request = HTTP.request(method, format!("{}/rest/v1{path}", *SUPABASE_URL)).header("apikey", key.as_str()).header("Authorization", format!("Bearer {key}"));
    if let Some(b) = body { request = request.json(&b); }
    let reply = request.dispatch().await?;
    let status = reply.status().as_u16();
    if status == 404 { return Err("applique supabase/migration-27.sql".into()); }
    if !reply.status().is_success() { return Err(format!("la base a répondu {status}")); }
    if status == 204 { return Ok(Value::Null); }
    reply.json().await
}

/// Versions de la base (publiées ou non) et versions inscrites dans le code du site.
pub fn versions_from(rows: &[Value]) -> Vec<VersionLinks> {
    let mut versions: Vec<VersionLinks> = rows.iter().map(|c| {
        let g = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let app = match g("app") { a if a.is_empty() => crate::data::DB_APP_SLUG.to_string(), a => a };
        let channel = if g("channel") == "beta" { "beta".into() } else { "stable".into() };
        VersionLinks { app, version: g("version"), channel, urls: ["download_url", "portable_url", "mac_url", "mac_portable_url", "linux_url", "linux_portable_url"].map(g) }
    }).collect();
    for app in crate::data::get_all_logiciels() {
        for v in &app.versions {
            if versions.iter().any(|x| x.app == app.slug && x.version == v.version) { continue; }
            let url = |f: Option<&crate::data::FileRef>| f.map(|f| f.url.clone()).unwrap_or_default();
            versions.push(VersionLinks { app: app.slug.clone(), version: v.version.clone(), channel: "stable".into(),
                urls: [v.setup.url.clone(), url(v.portable.as_ref()), url(v.mac_setup.as_ref()), url(v.mac_portable.as_ref()), url(v.linux_setup.as_ref()), url(v.linux_portable.as_ref())] });
        }
    }
    versions.retain(|v| v.app != "site");
    versions
}

pub async fn record(items: &[Item]) -> Result<(), String> {
    if items.is_empty() { return Ok(()); }
    let list: Vec<Value> = items.iter().map(|i| json!({ "url": i.url, "repo": i.repo, "app": i.app, "os": i.os, "kind": i.kind, "count": i.count })).collect();
    db(reqwest::Method::POST, "/rpc/record_downloads", Some(json!({ "items": list }))).await.map(|_| ())
}

/// Relevé planifié (toutes les 2 heures), sans personne connectée.
pub async fn snapshot() -> Result<usize, String> {
    let rows = db(reqwest::Method::GET, "/changelogs?order=published_at.desc&limit=500", None).await?;
    let versions = versions_from(rows.as_array().map(|a| a.as_slice()).unwrap_or(&[]));
    let (assets, errors) = read_assets(&versions).await;
    let items = classify(&versions, &assets);
    record(&items).await?;
    if errors.is_empty() { Ok(items.len()) } else { Err(errors.join(" ; ")) }
}

pub async fn events(now: DateTime<Utc>) -> Result<Vec<Value>, String> {
    let since = (now - Duration::days(380)).format("%Y-%m-%dT%H:%M:%SZ").to_string();
    Ok(db(reqwest::Method::POST, "/rpc/download_series", Some(json!({ "since": since }))).await?.as_array().cloned().unwrap_or_default())
}

fn midnight(day: NaiveDate) -> DateTime<Utc> {
    let local = day.and_hms_opt(0, 0, 0).expect("minuit");
    Paris.from_local_datetime(&local).earliest().map(|d| d.with_timezone(&Utc)).unwrap_or_else(|| Utc.from_utc_datetime(&local))
}

/// Tranches d'une période, de la plus ancienne à la plus récente : (libellé, début, fin).
pub fn slices(period: &str, now: DateTime<Utc>) -> Vec<(String, DateTime<Utc>, DateTime<Utc>)> {
    let local = now.with_timezone(&Paris);
    let today = local.date_naive();
    let day = |d: NaiveDate| format!("{} {}", d.day(), MONTHS[d.month0() as usize]);
    match period {
        // 12 tranches de 2 heures, calées sur les heures paires
        "24h" => {
            let hour = now - Duration::seconds(i64::from(local.minute()) * 60 + i64::from(local.second()));
            let end = hour + Duration::hours(if local.hour() % 2 == 0 { 2 } else { 1 });
            (0..12).rev().map(|i| {
                let from = end - Duration::hours(2 * (i + 1));
                (format!("{} h", from.with_timezone(&Paris).hour()), from, from + Duration::hours(2))
            }).collect()
        }
        "7d" => (0..7).rev().map(|i| {
            let d = today - Duration::days(i);
            (format!("{} {}", DAYS[d.weekday().num_days_from_monday() as usize], d.day()), midnight(d), midnight(d + Duration::days(1)))
        }).collect(),
        // 10 tranches de 3 jours, la dernière se termine aujourd'hui
        "30d" => (0..10).rev().map(|i| {
            let first = today - Duration::days(i * 3 + 2);
            (day(first), midnight(first), midnight(first + Duration::days(3)))
        }).collect(),
        _ => (0..12).rev().map(|i| {
            let index = today.year() * 12 + today.month0() as i32 - i;
            let month = |n: i32| NaiveDate::from_ymd_opt(n.div_euclid(12), n.rem_euclid(12) as u32 + 1, 1).expect("mois");
            (MONTHS[month(index).month0() as usize].to_string(), midnight(month(index)), midnight(month(index + 1)))
        }).collect(),
    }
}

/// Données du graphique : pour chaque « application|système|type », le total et les valeurs de chaque tranche.
pub fn payload(items: &[Item], events: &[Value], now: DateTime<Utc>) -> Value {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut totals: BTreeMap<String, u64> = BTreeMap::new();
    for i in items { *totals.entry(format!("{}|{}|{}", i.app, i.os, i.kind)).or_default() += i.count; }
    let parsed: Vec<(DateTime<Utc>, String, u64)> = events.iter().filter_map(|e| {
        let at = DateTime::parse_from_rfc3339(e["h"].as_str()?).ok()?.with_timezone(&Utc);
        Some((at, format!("{}|{}|{}", text(&e["app"]), text(&e["os"]), text(&e["kind"])), e["n"].as_u64()?))
    }).collect();
    let mut periods = Map::new();
    for period in ["24h", "7d", "30d", "1y"] {
        let list = slices(period, now);
        let mut series: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
        for (at, key, n) in &parsed {
            if let Some(i) = list.iter().position(|(_, from, to)| at >= from && at < to) {
                series.entry(key).or_insert_with(|| vec![0; list.len()])[i] += n;
            }
        }
        periods.insert(period.to_string(), json!({ "labels": list.iter().map(|s| s.0.clone()).collect::<Vec<_>>(), "series": series }));
    }
    json!({ "totals": totals, "periods": periods })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn utc(s: &str) -> DateTime<Utc> { DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc) }
    #[test]
    fn tranches_a_l_heure_de_paris() {
        let now = utc("2026-12-31T22:30:00Z"); // 23 h 30 à Paris
        let h = slices("24h", now);
        assert_eq!((h.len(), h[11].0.as_str(), h[0].0.as_str()), (12, "22 h", "0 h"));
        assert!(h[11].1 <= now && now < h[11].2);
        assert_eq!(slices("7d", now).last().unwrap().0, "jeu. 31");
        let m = slices("30d", now);
        assert_eq!((m.len(), m[9].0.as_str()), (10, "29 déc."));
        let y = slices("1y", utc("2026-12-31T23:30:00Z")); // déjà 2027 à Paris
        assert_eq!((y.len(), y[11].0.as_str(), y[10].0.as_str(), y[0].0.as_str()), (12, "janv.", "déc.", "févr."));
    }
    #[test]
    fn classe_et_additionne() {
        let base = "https://github.com/o/r/releases/download/v1";
        let v = VersionLinks { app: "a".into(), urls: [format!("{base}/x.exe"), String::new(), String::new(), String::new(), String::new(), String::new()], ..Default::default() };
        let asset = |name: &str, count| ("o/r".to_string(), Asset { url: format!("{base}/{name}"), name: name.into(), tag: "v1".into(), count });
        let items = classify(&[v], &[asset("x.exe", 5), asset("x-portable.exe", 2), asset("latest.json", 90)]);
        assert_eq!(items.len(), 2);
        let data = payload(&items, &[json!({ "h": "2026-12-31T10:00:00+00:00", "app": "a", "os": "Windows", "kind": "Setup", "n": 3 })], utc("2026-12-31T11:00:00Z"));
        assert_eq!(data["totals"]["a|Windows|Setup"], 5);
        assert_eq!(data["totals"]["a|Windows|Portable"], 2);
        assert_eq!(data["periods"]["7d"]["series"]["a|Windows|Setup"][6], 3);
    }
}
