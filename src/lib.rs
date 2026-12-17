//! Skript Apps 4.0 — site de la suite d'applications Skript (réécriture Rust/Axum du site Next.js 2.9). Point d'entrée Vercel : api/handler.rs
pub mod act;
pub mod app_login;
pub mod actions;
pub mod actions2;
pub mod badges;
pub mod components;
pub mod email;
pub mod privileged;
pub mod users;
pub mod announcements;
pub mod app_data;
pub mod config;
pub mod ctx;
pub mod data;
pub mod format;
pub mod locks;
pub mod password;
pub mod pc;
pub mod pages;
pub mod routes;
pub mod sb;
pub mod screens;
pub mod ui;

pub use routes::router;
