//! Équivalent de src/lib/supabase.ts : PostgREST (/rest/v1), GoTrue (/auth/v1), session, profil courant.
use crate::config::{SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::ctx::Ctx;
use crate::format::now_ms;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use once_cell::sync::Lazy;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub static HTTP: Lazy<reqwest::Client> = Lazy::new(reqwest::Client::new);

// ---------------------------------------------------------------- types
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PcConfig {
    #[serde(default)] pub r#type: Option<String>,
    #[serde(default)] pub cpu_brand: Option<String>,
    #[serde(default)] pub cpu_model: Option<String>,
    #[serde(default)] pub ram_size: Option<String>,
    #[serde(default)] pub ram_speed: Option<String>,
    #[serde(default)] pub gpu_brand: Option<String>,
    #[serde(default)] pub gpu_model: Option<String>,
    #[serde(default)] pub storage_type: Option<String>,
    #[serde(default)] pub storage_size: Option<String>,
    #[serde(default)] pub storage_tech: Option<String>,
}

fn de_pc<'de, D: serde::Deserializer<'de>>(d: D) -> Result<PcConfig, D::Error> {
    Ok(Option::<PcConfig>::deserialize(d).unwrap_or(None).unwrap_or_default())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)] pub id: String,
    #[serde(default)] pub email: Option<String>,
    #[serde(default)] pub username: Option<String>,
    #[serde(default)] pub role: String,
    #[serde(default)] pub beta_status: String,
    #[serde(default)] pub beta_motivation: Option<String>,
    #[serde(default)] pub beta_rejected_at: Option<String>,
    #[serde(default)] pub windows_setup: Option<String>,
    #[serde(default)] pub windows_version: Option<String>,
    #[serde(default, deserialize_with = "de_pc")] pub pc_config: PcConfig,
    #[serde(default)] pub bio: Option<String>,
    #[serde(default)] pub badge_title: Option<String>,
    #[serde(default)] pub show_config: bool,
    #[serde(default)] pub friends_visibility: String,
    #[serde(default)] pub notify_major: bool,
    #[serde(default)] pub notify_beta: bool,
    #[serde(default)] pub banned_until: Option<String>,
    #[serde(default)] pub ban_permanent: bool,
    #[serde(default)] pub ban_reason: Option<String>,
    #[serde(default)] pub created_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Announcement {
    pub id: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub message: String,
    #[serde(default)] pub level: String,
    #[serde(default)] pub audience: String,
    /// "all" (site et applications), "site" ou le slug d'une application
    #[serde(default)] pub scope: String,
    #[serde(default)] pub starts_at: String,
    #[serde(default)] pub ends_at: String,
}

/// Version stable publiée (table changelogs)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StableChangelog {
    #[serde(default)] pub version: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub content: Option<String>,
    #[serde(default)] pub download_url: Option<String>,
    #[serde(default)] pub portable_url: Option<String>,
    #[serde(default)] pub mac_url: Option<String>,
    #[serde(default)] pub mac_portable_url: Option<String>,
    #[serde(default)] pub linux_url: Option<String>,
    #[serde(default)] pub linux_portable_url: Option<String>,
    #[serde(default)] pub published_at: String,
    /// slug de l'application (vide = Skript Draft, pour les lignes d'avant la 4.0)
    #[serde(default)] pub app: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Locks {
    pub ideas: bool, pub bugs_stable: bool, pub bugs_beta: bool, pub help: bool, pub signup: bool, pub login: bool,
    pub stable_dl: bool, pub beta_dl: bool, pub old_dl: bool, pub all_dl: bool,
}

pub struct SbResult {
    pub ok: bool,
    pub status: u16,
    pub data: Option<Value>,
    pub error: Option<String>,
    pub headers: HeaderMap,
}
impl SbResult {
    pub fn rows<T: serde::de::DeserializeOwned>(&self) -> Vec<T> {
        match &self.data { Some(Value::Array(a)) => a.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect(), _ => vec![] }
    }
    pub fn first<T: serde::de::DeserializeOwned>(&self) -> Option<T> { self.rows::<T>().into_iter().next() }
}

#[derive(Clone, Default)]
pub enum Auth { #[default] Session, Anon, Token(Option<String>) }

#[derive(Default)]
pub struct Opts {
    pub method: Option<&'static str>,
    pub body: Option<Value>,
    pub auth: Auth,
    pub prefer: Option<String>,
    pub headers: Vec<(String, String)>,
}
impl Opts {
    pub fn anon() -> Self { Opts { auth: Auth::Anon, ..Default::default() } }
    pub fn post(body: Value) -> Self { Opts { method: Some("POST"), body: Some(body), ..Default::default() } }
    pub fn post_anon(body: Value) -> Self { Opts { method: Some("POST"), body: Some(body), auth: Auth::Anon, ..Default::default() } }
}

// ---------------------------------------------------------------- JWT / session
fn jwt_payload(token: &str) -> Option<Value> {
    let p = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(p.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}
fn jwt_exp(token: &str) -> i64 {
    jwt_payload(token).and_then(|v| v.get("exp").and_then(|e| e.as_f64())).map(|e| e as i64).unwrap_or(0)
}
pub fn is_token_fresh(token: &str, margin_ms: i64) -> bool {
    jwt_exp(token) * 1000 > now_ms() + margin_ms
}

pub struct AuthSession { pub access_token: String, pub refresh_token: String, pub expires_in: i64 }

pub async fn refresh_session(refresh: &str) -> Option<AuthSession> {
    if SUPABASE_URL.is_empty() || SUPABASE_ANON_KEY.is_empty() { return None; }
    let r = HTTP.post(format!("{}/auth/v1/token?grant_type=refresh_token", *SUPABASE_URL))
        .header("apikey", SUPABASE_ANON_KEY.as_str())
        .json(&serde_json::json!({ "refresh_token": refresh }))
        .dispatch().await.ok()?;
    if !r.status().is_success() { return None; }
    let j: Value = r.json().await.ok()?;
    Some(AuthSession {
        access_token: j.get("access_token")?.as_str()?.to_string(),
        refresh_token: j.get("refresh_token")?.as_str()?.to_string(),
        expires_in: j.get("expires_in").and_then(|v| v.as_i64()).unwrap_or(3600),
    })
}

/// Jeton d'accès valide pour la requête en cours (marge 30 s), rafraîchi si nécessaire
pub async fn get_session(ctx: &Ctx) -> Option<String> {
    let (access, refresh) = ctx.with(|i| (i.access.clone(), i.refresh.clone()));
    if let Some(a) = &access { if is_token_fresh(a, 30_000) { return access; } }
    let refresh = refresh?;
    let fresh = refresh_session(&refresh).await?;
    ctx.set_session(&fresh.access_token, &fresh.refresh_token, fresh.expires_in);
    Some(fresh.access_token)
}

// ---------------------------------------------------------------- supabaseFetch / rest
fn extract_error(data: &Value, status: u16) -> String {
    if let Value::Object(d) = data {
        let msg = ["message", "msg", "error_description", "error"].iter().filter_map(|k| d.get(*k)).find(|v| !v.is_null());
        if let Some(Value::String(s)) = msg { if !s.is_empty() { return s.clone(); } }
    }
    format!("Erreur {status}")
}

pub async fn supabase_fetch(ctx: &Ctx, path: &str, opts: Opts) -> SbResult {
    if SUPABASE_URL.is_empty() || SUPABASE_ANON_KEY.is_empty() {
        return SbResult { ok: false, status: 500, data: None, error: Some("Supabase n’est pas configuré (variables d’environnement manquantes).".into()), headers: HeaderMap::new() };
    }
    let token: Option<String> = match &opts.auth {
        Auth::Anon => None,
        Auth::Token(t) => t.clone(),
        Auth::Session => get_session(ctx).await,
    };
    let bearer = token.filter(|t| !t.is_empty()).unwrap_or_else(|| SUPABASE_ANON_KEY.clone());
    let method = reqwest::Method::from_bytes(opts.method.unwrap_or("GET").as_bytes()).unwrap_or(reqwest::Method::GET);
    let mut rb = HTTP.request(method, format!("{}{}", *SUPABASE_URL, path))
        .header("apikey", SUPABASE_ANON_KEY.as_str())
        .header("Authorization", format!("Bearer {bearer}"))
        .header("Content-Type", "application/json")
        .header("Prefer", opts.prefer.clone().unwrap_or_else(|| "return=representation".into()));
    for (k, v) in &opts.headers {
        if let (Ok(n), Ok(val)) = (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(v)) { rb = rb.header(n, val); }
    }
    if let Some(b) = &opts.body { rb = rb.body(b.to_string()); }
    let res = match rb.dispatch().await {
        Ok(r) => r,
        Err(_) => return SbResult { ok: false, status: 0, data: None, error: Some("Impossible de joindre Supabase.".into()), headers: HeaderMap::new() },
    };
    let status = res.status().as_u16();
    let headers = res.headers().clone();
    let text = res.text().await.unwrap_or_default();
    let data: Value = if text.is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::String(text)) };
    if !(200..300).contains(&status) {
        return SbResult { ok: false, status, error: Some(extract_error(&data, status)), data: None, headers };
    }
    SbResult { ok: true, status, data: Some(data), error: None, headers }
}

/// Raccourci PostgREST : rest(ctx, "/profiles?select=*", opts)
/// Le chemin est copié tout de suite : le futur ne l'emprunte pas (indispensable pour `tokio::join!` avec des `format!` temporaires)
pub fn rest<'a>(ctx: &'a Ctx, path: &str, opts: Opts) -> impl std::future::Future<Output = SbResult> + 'a {
    let full = format!("/rest/v1{path}");
    async move { supabase_fetch(ctx, &full, opts).await }
}

/// Nombre de lignes (en-tête Content-Range)
pub async fn supabase_count(ctx: &Ctx, path: &str) -> i64 {
    let sep = if path.contains('?') { "&" } else { "?" };
    let r = rest(ctx, &format!("{path}{sep}select=id&limit=1"), Opts { prefer: Some("count=exact".into()), ..Default::default() }).await;
    r.headers.get("content-range").and_then(|v| v.to_str().ok()).and_then(|s| s.split('/').nth(1)).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0)
}

// ---------------------------------------------------------------- helpers serveur
pub struct CurrentUser { pub id: String, pub email: String }

/// L'identité est lue dans le jeton (aucun appel réseau), comme dans l'app d'origine
pub async fn get_current_user(ctx: &Ctx) -> Option<CurrentUser> {
    let token = get_session(ctx).await?;
    let p = jwt_payload(&token)?;
    let id = p.get("sub")?.as_str().filter(|s| !s.is_empty())?.to_string();
    Some(CurrentUser { id, email: p.get("email").and_then(|e| e.as_str()).unwrap_or("").to_string() })
}

pub async fn get_current_profile(ctx: &Ctx) -> Option<Profile> {
    if let Some(m) = ctx.with(|i| i.profile.clone()) { return m; }
    let p = load_profile(ctx).await;
    ctx.with(|i| i.profile = Some(p.clone()));
    p
}

async fn load_profile(ctx: &Ctx) -> Option<Profile> {
    let user = get_current_user(ctx).await?;
    let read = || async { rest(ctx, &format!("/profiles?id=eq.{}&select=*", user.id), Opts::default()).await.first::<Profile>() };
    if let Some(p) = read().await { return Some(p); }
    // Profil absent : création à la volée
    // (user.email ?? "membre").split("@")[0].slice(0, 24) : l'e-mail vaut "" si absent du jeton, comme dans l'app d'origine
    let uname: String = user.email.split('@').next().unwrap_or("").chars().take(24).collect();
    let created = rest(ctx, "/profiles", Opts {
        method: Some("POST"),
        body: Some(serde_json::json!({ "id": user.id, "email": user.email, "username": uname })),
        prefer: Some("resolution=ignore-duplicates,return=representation".into()),
        ..Default::default()
    }).await;
    if let Some(p) = created.first::<Profile>() { return Some(p); }
    read().await
}

/// Sur Workers, les futurs réseau ne sont pas `Send` alors qu'Axum l'exige. Un Worker n'a qu'un seul fil :
/// la requête et la lecture de la réponse sont enveloppées ensemble dans `SendFuture`.
pub struct Reply { status: reqwest::StatusCode, headers: HeaderMap, body: String }

impl Reply {
    pub fn status(&self) -> reqwest::StatusCode { self.status }
    pub fn headers(&self) -> &HeaderMap { &self.headers }
    pub async fn text(self) -> Result<String, String> { Ok(self.body) }
    pub async fn json<T: serde::de::DeserializeOwned>(self) -> Result<T, String> { serde_json::from_str(&self.body).map_err(|e| e.to_string()) }
}

pub trait Dispatch {
    fn dispatch(self) -> impl std::future::Future<Output = Result<Reply, String>> + Send;
}

impl Dispatch for reqwest::RequestBuilder {
    fn dispatch(self) -> impl std::future::Future<Output = Result<Reply, String>> + Send {
        worker::send::SendFuture::new(async move {
            let res = self.send().await.map_err(|e| e.to_string())?;
            let (status, headers) = (res.status(), res.headers().clone());
            Ok(Reply { status, headers, body: res.text().await.map_err(|e| e.to_string())? })
        })
    }
}

