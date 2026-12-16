//! État d'une requête : cookies de session, chemin demandé, cookies à écrire, et mémo « par requête »
//! (équivalent du `cache()` de React : dédoublonne les lectures d'une même requête, sans rien conserver ensuite).
use crate::config::{is_production, ACCESS_COOKIE, REFRESH_COOKIE};
use crate::sb::{Locks, Profile, StableChangelog};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Inner {
    pub path: String,
    pub access: Option<String>,
    pub refresh: Option<String>,
    pub set_cookies: Vec<String>,
    pub profile: Option<Option<Profile>>,
    pub locks: Option<Locks>,
    /// clés de site_settings actuellement bloquées (globales et par application)
    pub lock_keys: Option<Vec<String>>,
    pub stable: Option<Vec<StableChangelog>>,
    /// slugs des applications ayant au moins une version bêta publiée
    pub beta_apps: Option<Vec<String>>,
}

#[derive(Clone, Default)]
pub struct Ctx(pub Arc<Mutex<Inner>>);

impl Ctx {
    pub fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
    pub fn path(&self) -> String {
        self.with(|i| i.path.clone())
    }

    /// Cookies de session (HttpOnly, SameSite=Lax, Path=/, Secure en production)
    pub fn set_session(&self, access: &str, refresh: &str, expires_in: i64) {
        let secure = if is_production() { "; Secure" } else { "" };
        let a = format!("{ACCESS_COOKIE}={access}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{secure}", expires_in.max(60));
        let r = format!("{REFRESH_COOKIE}={refresh}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{secure}", 60 * 60 * 24 * 30);
        self.with(|i| {
            i.access = Some(access.to_string());
            i.refresh = Some(refresh.to_string());
            i.set_cookies.retain(|c| !c.starts_with(ACCESS_COOKIE) && !c.starts_with(REFRESH_COOKIE));
            i.set_cookies.push(a);
            i.set_cookies.push(r);
            i.profile = None;
        });
    }

    pub fn clear_session(&self) {
        let del = |n: &str| format!("{n}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0");
        self.with(|i| {
            i.access = None;
            i.refresh = None;
            i.set_cookies.retain(|c| !c.starts_with(ACCESS_COOKIE) && !c.starts_with(REFRESH_COOKIE));
            i.set_cookies.push(del(ACCESS_COOKIE));
            i.set_cookies.push(del(REFRESH_COOKIE));
            i.profile = None;
        });
    }
}

