# Skript Draft 3.0 — état de la migration Next.js 2.9 → Rust (Axum / Vercel)

**Tout le périmètre de `export_website.txt` est écrit en Rust, mais RIEN n'a été compilé** (aucun toolchain Rust ni réseau lors de la génération).
Avant tout déploiement : `cargo generate-lockfile && cargo check`, corriger les erreurs de compilation éventuelles (probables : écrit sans compilateur), puis comparer le rendu avec la prod 2.9.

## Correspondance
| Source 2.9 | Rust 3.0 |
|---|---|
| middleware, supabase.ts, format.ts, act.ts, app-data.ts, locks.ts, announcements.ts, screenshots.js, password.ts, pc.ts, badges.ts, email.ts, privileged.ts, users.ts | `src/*.rs` (build.rs pour les captures) |
| data/changelog.js, logiciels.js | `data/*.json` + `src/data.rs` |
| layout, Topbar, TabBar, MobileNav, BanScreen, AnnouncementBar, Pill, UserLink, BadgePill, TextBlock, StatsGrid, PcConfigFields, BugForm, BanForm, ReportForm, Select, ScreenshotInput, EvidenceInput | `src/ui.rs`, `src/components.rs`, `public/js/app.js`, `public/js/forms.js` |
| pages publiques de l'appli (`/`, `/[slug]/*`) | `src/pages/public.rs` |
| `/login`, `/forgot-password`, `/reset-password` | `src/pages/auth.rs` |
| `/dashboard`, `/settings`, `/friends`, `/beta`, `/appeal` | `src/pages/account.rs` |
| `/changelogs`, `/news`, `/roadmap`, `/help`, `/bug` | `src/pages/content.rs` |
| `/help/[id]`, `/u/[username]` | `src/pages/social.rs` |
| `/admin` (10 onglets, ManagePanel) | `src/pages/admin.rs`, `src/pages/admin2.rs` |
| `actions.ts`, `actions2.ts` | `src/actions.rs`, `src/actions2.rs` → `POST /actions/<nom-en-kebab>` |
| API session / keep-alive / auth confirm / logout | `src/routes.rs` |

## Écarts connus à valider
- Pas de navigation côté client : pages rechargées (pastille d'onglets animée via `sessionStorage`).
- Inter chargée depuis Google Fonts ; `--font-inter` = `'Inter'`.
- `fmt_date_time` : « 12 déc. 2026, 16:27 » (ICU récent) ; tri alphabétique des membres sans collation `fr` complète.
- Aucun cache `revalidate` : chaque requête relit Supabase.
- Les actions renvoient 303 (POST → redirection), `/auth/confirm` 307.
- Le champ `Select` et les envois Storage lisent l'URL/clé Supabase via des attributs `data-*` rendus côté serveur (mêmes variables `NEXT_PUBLIC_*`).
- Runtime Vercel Rust : `vercel_runtime` 1.1 (sans feature `axum`, inexistante) ; `api/handler.rs` convertit la requête Vercel vers Axum et inversement. Le chemin reçu après la réécriture `/(.*)` → `/api/handler` reste à confirmer au premier déploiement.
