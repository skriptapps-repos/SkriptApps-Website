//! Aides communes aux pages (query params, champ mot de passe)
use crate::password::PASSWORD_RULES;
use maud::{html, Markup};
use std::collections::HashMap;

pub type Q = HashMap<String, String>;
/// first(sp.x) : première valeur, "" si absente
pub fn first(q: &Q, k: &str) -> String { q.get(k).cloned().unwrap_or_default() }
pub fn opt(q: &Q, k: &str) -> Option<String> { q.get(k).cloned().filter(|v| !v.is_empty()) }

#[derive(Default)]
pub struct Pw<'a> { pub name: &'a str, pub autocomplete: &'a str, pub required: bool, pub minlength: Option<u32>, pub rules: bool }

pub fn password_input(p: Pw) -> Markup {
    html! {
        span class="ac-pw" data-pw {
            input class="ac-input" type="password" name=(p.name) autocomplete=(p.autocomplete) required[p.required] minlength=[p.minlength];
            button type="button" class="ac-pw-btn" aria-label="Afficher le mot de passe" aria-pressed="false" title="Afficher le mot de passe" {
                svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" { path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" {} circle cx="12" cy="12" r="3" {} }
            }
        }
        @if p.rules {
            ul class="ac-rules" aria-label="Règles du mot de passe" { @for (_, l) in PASSWORD_RULES.iter() { li { span aria-hidden="true" { "•" } " " (l) } } }
        }
    }
}

