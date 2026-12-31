//! Équivalent de src/lib/format.ts (dates en fr-FR, fuseau Europe/Paris) + libellés
use chrono::{DateTime, Datelike, NaiveDateTime, TimeZone, Timelike, Utc};
use chrono_tz::Europe::Paris;

pub const MOIS_LONG: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
pub const MOIS_COURT: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// Équivalent de `new Date(iso)` pour les dates renvoyées par Supabase
pub fn parse_iso(iso: &str) -> Option<DateTime<Utc>> {
    let s = iso.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.with_timezone(&Utc));
    }
    // « 2026-11-30 12:00:00+00 » / sans fuseau (traité comme UTC, comme Date.parse sur un format ISO sans « Z »… en heure locale du serveur = UTC sur Vercel)
    let s2 = s.replace(' ', "T");
    for f in ["%Y-%m-%dT%H:%M:%S%.f%#z", "%Y-%m-%dT%H:%M:%S%.f%z"] {
        if let Ok(d) = DateTime::parse_from_str(&s2, f) {
            return Some(d.with_timezone(&Utc));
        }
    }
    if let Ok(n) = NaiveDateTime::parse_from_str(&s2, "%Y-%m-%dT%H:%M:%S%.f") {
        return Some(Utc.from_utc_datetime(&n));
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0)?));
    }
    None
}

/// Date.parse(iso) en millisecondes (0 si invalide, comme `|| 0` dans l'app)
pub fn ms(iso: &str) -> i64 {
    parse_iso(iso).map(|d| d.timestamp_millis()).unwrap_or(0)
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn paris(d: DateTime<Utc>) -> DateTime<chrono_tz::Tz> {
    d.with_timezone(&Paris)
}

/// « 12 décembre 2026 »
pub fn fmt_date(iso: Option<&str>) -> String {
    match iso.filter(|s| !s.is_empty()).and_then(parse_iso) {
        Some(d) => {
            let p = paris(d);
            format!("{} {} {}", p.day(), MOIS_LONG[p.month0() as usize], p.year())
        }
        None => String::new(),
    }
}

/// « 12 déc. 2026, 16:27 »
pub fn fmt_date_time(iso: Option<&str>) -> String {
    match iso.filter(|s| !s.is_empty()).and_then(parse_iso) {
        Some(d) => {
            let p = paris(d);
            format!("{} {} {}, {:02}:{:02}", p.day(), MOIS_COURT[p.month0() as usize], p.year(), p.hour(), p.minute())
        }
        None => String::new(),
    }
}

/// « 12 déc. 2026, 16:27:03 »
pub fn fmt_date_time_sec(iso: Option<&str>) -> String {
    match iso.filter(|s| !s.is_empty()).and_then(parse_iso) {
        Some(d) => {
            let p = paris(d);
            format!("{} {} {}, {:02}:{:02}:{:02}", p.day(), MOIS_COURT[p.month0() as usize], p.year(), p.hour(), p.minute(), p.second())
        }
        None => String::new(),
    }
}

/// « 1er décembre 2026 » (formatDate de src/lib/app-data.ts et src/data/logiciels.js)
pub fn fmt_release_date(day: u32, month: u32, year: i32) -> String {
    let d = if day == 1 { "1er".to_string() } else { day.to_string() };
    format!("{d} {} {year}", MOIS_LONG[(month as usize).saturating_sub(1).min(11)])
}

/// Date de publication Supabase → « 1er décembre 2026 » (jour/mois/année à Paris)
pub fn fmt_release_iso(iso: &str) -> String {
    match parse_iso(iso) {
        Some(d) => {
            let p = paris(d);
            fmt_release_date(p.day(), p.month(), p.year())
        }
        None => fmt_release_date(0, 1, 0), // new Date(invalid) → NaN : l'app afficherait « NaN undefined NaN »
    }
}

/// ISO → valeur d'un <input type="datetime-local"> (heure de Paris)
pub fn to_input_date_time(iso: &str) -> String {
    match parse_iso(iso) {
        Some(d) => {
            let p = paris(d);
            format!("{:04}-{:02}-{:02}T{:02}:{:02}", p.year(), p.month(), p.day(), p.hour(), p.minute())
        }
        None => String::new(),
    }
}

/// Valeur d'un <input type="datetime-local"> (heure de Paris) → ISO UTC
pub fn paris_local_to_iso(value: &str) -> Option<String> {
    let b = value.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' {
        return None;
    }
    let n = |a: usize, z: usize| value.get(a..z)?.parse::<u32>().ok();
    let (y, mo, d, h, mi) = (value.get(0..4)?.parse::<i32>().ok()?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?);
    let naive = chrono::NaiveDate::from_ymd_opt(y, mo, d)?.and_hms_opt(h, mi, 0)?;
    let as_utc = Utc.from_utc_datetime(&naive);
    let p = paris(as_utc).naive_local();
    let offset = p - naive;
    let res = as_utc.naive_utc() - offset;
    Some(Utc.from_utc_datetime(&res).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
}

/// Date à partir de laquelle on peut re-postuler (7 jours après un refus), ou None
pub fn beta_retry_date(rejected_at: Option<&str>) -> Option<DateTime<Utc>> {
    let r = rejected_at.filter(|s| !s.is_empty())?;
    let end = ms(r) + 7 * 24 * 3600 * 1000;
    if end > now_ms() { DateTime::from_timestamp_millis(end) } else { None }
}

pub fn role_label(r: &str) -> &'static str {
    match r { "beta" => "Bêta-Testeur", "moderator" => "Modérateur", "admin" => "Admin", _ => "Membre" }
}
pub fn severity_label(r: &str) -> &'static str {
    match r { "low" => "Faible", "critical" => "Critique", _ => "Normale" }
}
pub fn bug_status_label(r: &str) -> &'static str {
    match r { "in_progress" => "En cours", "resolved" => "Résolu", "closed" => "Fermé", _ => "Ouvert" }
}
pub fn feature_status_label(r: &str) -> &'static str {
    match r { "planned" => "Planifié", "in_progress" => "En cours", "completed" => "Terminé", "declined" => "Refusé", _ => "À l’étude" }
}
/// Une idée reste ouverte tant qu'elle n'est ni terminée ni refusée.
pub fn idea_closed(status: &str) -> bool { matches!(status, "completed" | "declined") }
pub fn release_type_label(r: &str) -> &'static str {
    match r { "minor" => "Mineure", "patch" => "Correctif", "hotfix" => "Hotfix", "beta" => "Bêta", _ => "Majeure" }
}

pub const REPORT_REASONS: [(&str, &str); 6] = [
    ("spam", "Spam ou publicité"),
    ("harassment", "Harcèlement, insultes"),
    ("inappropriate", "Contenu inapproprié"),
    ("impersonation", "Usurpation d’identité"),
    ("dangerous", "Contenu dangereux ou illégal"),
    ("other", "Autre (description obligatoire)"),
];
pub const BAN_REASONS: [(&str, &str); 8] = [
    ("spam", "Spam ou publicité"),
    ("harassment", "Harcèlement, insultes"),
    ("inappropriate", "Contenu inapproprié"),
    ("impersonation", "Usurpation d’identité"),
    ("dangerous", "Contenu dangereux ou illégal"),
    ("cheating", "Abus ou triche"),
    ("multi_account", "Comptes multiples"),
    ("other", "Autre (description obligatoire)"),
];
pub const BAN_UNITS: [(&str, &str); 5] = [("hours", "Heures"), ("days", "Jours"), ("weeks", "Semaines"), ("months", "Mois"), ("years", "Années")];
pub const ANNOUNCE_LEVELS: [(&str, &str); 4] = [("low", "Faible (vert)"), ("medium", "Modéré (jaune)"), ("high", "Grave (rouge)"), ("special", "Annonce spéciale (violet)")];
pub const ANNOUNCE_AUDIENCES: [(&str, &str); 4] = [("admin", "Administrateurs"), ("moderator", "Modérateurs"), ("beta", "Bêta-testeurs"), ("all", "Tout le monde")];
pub fn report_target_label(t: &str) -> &'static str {
    match t { "profile" => "Profil", "username" => "Pseudo", "bio" => "Bio", "idea" => "Idée", "help_post" => "Sujet du forum", "help_comment" => "Commentaire du forum", _ => "" }
}

/// encodeURIComponent (JavaScript)
pub fn enc(s: &str) -> String {
    use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
    const KEEP: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    utf8_percent_encode(s, KEEP).to_string()
}
