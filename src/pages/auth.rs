//! /login, /forgot-password, /reset-password
use super::common::*;
use crate::ctx::Ctx;
use crate::locks::get_locks;
use crate::sb::{get_current_profile, get_current_user};
use crate::ui::{flash, render, Page};
use axum::response::Response;
use maud::html;

pub async fn login(ctx: &Ctx, q: &Q) -> Response {
    if get_current_profile(ctx).await.is_some() { return crate::act::redirect("/dashboard"); }
    let next = first(q, "next");
    let locks = get_locks(ctx).await;
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Mon compte Skript Apps" } p class="muted" { "Connecte-toi pour signaler un bug, voter pour des idées ou postuler au programme Bêta-Testeur." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            div class="ac-grid2" {
                section class="ac-card" id="connexion" {
                    h2 { "Connexion" }
                    form action="/actions/login" method="post" class="ac-form" {
                        input type="hidden" name="next" value=(next);
                        label class="ac-field" { span { "Adresse e-mail" } input class="ac-input" type="email" name="email" autocomplete="email" required; }
                        label class="ac-field" { span { "Mot de passe" } (password_input(Pw { name: "password", autocomplete: "current-password", required: true, ..Default::default() })) }
                        @if locks.login { p class="ac-warn" role="status" { "🔒 La connexion est temporairement réservée aux administrateurs." } }
                        button type="submit" class="btn btn-primary" { "Se connecter" }
                        a href="/forgot-password" class="muted small" { "Mot de passe oublié ?" }
                    }
                }
                section class="ac-card" id="inscription" {
                    h2 { "Créer un compte" }
                    form action="/actions/signup" method="post" class="ac-form" {
                        label class="ac-field" { span { "Pseudo (3 à 24 car. : lettres, chiffres, . _ -)" } input class="ac-input" type="text" name="username" minlength="3" maxlength="24" pattern="[A-Za-z0-9._\\-]{3,24}" title="Lettres, chiffres, point, tiret ou underscore" autocomplete="nickname" required; }
                        label class="ac-field" { span { "Adresse e-mail" } input class="ac-input" type="email" name="email" autocomplete="email" required; }
                        label class="ac-field" { span { "Mot de passe" } (password_input(Pw { name: "password", autocomplete: "new-password", required: true, minlength: Some(8), rules: true })) }
                        @if locks.signup { p class="ac-warn" role="status" { "⛔ Les inscriptions sont temporairement fermées." } }
                        button type="submit" class="btn btn-primary" disabled[locks.signup] { "Créer mon compte" }
                    }
                }
            }
        }
    };
    render(ctx, Page::titled("Connexion", body)).await
}

pub async fn forgot_password(ctx: &Ctx, q: &Q) -> Response {
    if get_current_profile(ctx).await.is_some() { return crate::act::redirect("/dashboard#securite"); }
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Mot de passe oublié" } p class="muted" { "Indique l’adresse e-mail de ton compte : tu recevras un lien pour choisir un nouveau mot de passe." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            section class="ac-card" {
                form action="/actions/request-password-reset" method="post" class="ac-form" {
                    label class="ac-field" { span { "Adresse e-mail" } input class="ac-input" type="email" name="email" autocomplete="email" required; }
                    div class="ac-actions" { button type="submit" class="btn btn-primary" { "Envoyer le lien" } a href="/login" class="btn" { "Retour à la connexion" } }
                }
            }
        }
    };
    render(ctx, Page::titled("Mot de passe oublié", body)).await
}

pub async fn reset_password(ctx: &Ctx, q: &Q) -> Response {
    let user = get_current_user(ctx).await;
    let body = html! {
        div class="ac-wrap page-in" {
            section class="panel ac-head" { div class="grow" { h1 { "Choisir un nouveau mot de passe" } p class="muted" { "Page de réinitialisation du mot de passe." } } }
            (flash(opt(q, "ok").as_deref(), opt(q, "error").as_deref()))
            @if user.is_some() {
                section class="ac-card" {
                    form action="/actions/reset-password" method="post" class="ac-form" {
                        label class="ac-field" { span { "Nouveau mot de passe" } (password_input(Pw { name: "new_password", autocomplete: "new-password", required: true, minlength: Some(8), rules: true })) }
                        label class="ac-field" { span { "Confirmer le mot de passe" } (password_input(Pw { name: "confirm_password", autocomplete: "new-password", required: true, minlength: Some(8), rules: false })) }
                        div { button type="submit" class="btn btn-primary" { "Enregistrer le mot de passe" } }
                    }
                }
            } @else {
                section class="ac-card" {
                    p data-recovery class="ac-alert ok" role="status" { "Vérification du lien…" }
                    p class="muted small" style="margin-top:.8rem" { "Pas de lien en cours ? " a href="/forgot-password" { "Demander un nouvel e-mail" } }
                }
            }
        }
    };
    render(ctx, Page::titled("Nouveau mot de passe", body)).await
}

