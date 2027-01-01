# Skript Apps 4.3 — état de la migration Next.js 2.9 → Rust (Axum / Vercel)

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

## Version 4.0 — Skript Apps (site de toute la suite)
- **Accueil = Skript Apps** (`/`), catalogue `/apps`, et **une URL par application** : `/skript-draft`, `/skript-matrix`, `/skript-board`… (22 applications, données dans `data/apps.json`, icônes dans `public/icons/`).
- Chaque application a sa présentation complète, **aux couleurs de son icône** (variables `--app-accent`, `--app-accent2`, `--app-fond` posées par `theme_style()` ; classe CSS `.app-themed`).
- Seule **Skript Draft** est sortie. Les autres affichent « Pas encore sortie » ; `/[slug]/latest|download|archives|changelogs` renvoient une page explicative. Une application devient « sortie » automatiquement dès qu'un changelog **stable** est publié pour elle dans le panel admin (« Versions et changelogs » → champ Application).
- Nouveau menu « Applications » (méga-menu par catégorie sur bureau, liste dépliable sur mobile).
- Rapports de bug, idées et changelogs sont **liés à une application** (colonne `app`), avec filtres par application (site et panel admin).
- Panel admin → Restrictions : restrictions de toute la suite **+ 7 restrictions par application** (clés `app:<slug>:<restriction>` dans `site_settings`).
- **Migrations à exécuter dans l'ordre : `migration-12.sql`, `migration-13.sql`, `migration-14.sql` puis `migration-15.sql` puis `migration-16.sql` (4.3).**
- Toujours **non compilé** : lancer `cargo generate-lockfile && cargo check` avant de déployer.

## Version 4.1
- **22 applications** : ajout de **Skript QuickDrop** (`data/apps.json`, `public/icons/quickdrop.svg`).
- **Statuts automatiques** : version stable publiée → « Disponible » (vert) ; version bêta seule → « Bêta » (violet, via la fonction SQL `beta_apps()`) ; sinon « Bientôt ». Tous les textes (compteurs, accords, notes) se calculent à partir de ces statuts ; plus aucun nom d'application sortie n'est écrit en dur.
- Bouton « Télécharger » de la barre : application affichée si elle est sortie, sinon **dernière release publiée** de la suite.
- Icônes : les 20 SVG avaient un `xmlns` invalide (`http://w3.org`) → corrigé, elles s'affichent désormais en `<img>`.
- Barre de navigation : « Idées et roadmap » → « Idées », nouveau bouton « Signaler un bug », menu mobile dès 1100 px, boutons Applications / Bêtas strictement identiques aux autres onglets.
- Actualités et forum d'aide : portée (général / site internet / application) + filtres. **Migration 14 requise.**
- Signaler un bug : choix de l'application puis formulaire adapté. Bêtas : « Toutes les bêtas » par défaut, filtre par application.
- Animations de glissement + fondu : menus de restrictions par application et « Modifier cette actualité » (admin).
- Barre de défilement personnalisée aux couleurs de la suite, ombres du menu Applications adoucies, survol du bouton dégradé corrigé (plus de clignotement).
- Toujours **non compilé** : lancer `cargo generate-lockfile && cargo check` avant de déployer.

## Version 4.2
- Versions : liens **Windows / macOS / Linux** (setup + portable, 6 maximum). Les deux liens Windows sont obligatoires pour publier ; les systèmes compatibles affichés se déduisent des liens de la dernière version. **Migration 15 requise.**
- **Configuration recommandée** par application (bas de la page de présentation, pages « Dernière version » et « Télécharger »). Valeurs par défaut dans `data/apps.json` (clé `config`), modifiables élément par élément dans Admin > Versions et changelogs (table `app_configs`).
- Corrigé : texte des boutons grisés non centré ; animation de fermeture du menu Applications ; animation du formulaire « Signaler » (idées, aide, profils) ; « Applications non signées ».


## Version 4.3
- **Avertissements** : nouvel onglet Admin > Avertissements (table `site_warnings`, **migration 16 requise**). Cible au choix (site entier ou une application), titre, description, couleur (jaune modéré / rouge grave / violet spécial), durée définie (ou sans limite), modification et suppression. Affichage : page de présentation + « Dernière version » de l'application, ou page d'accueil pour le site entier.
- **Skript QuickDrop** : message sur ses pages tant que la dernière version publiée est la 1.1.0 (la 1.0.0 n'a jamais été publiée) ; masqué dès qu'une autre version est la plus récente.
- **Configuration recommandée** : marges intérieures ajoutées dans la carte (texte plus aéré).
- **Skript Draft** : ajout des versions 1.4.0 (6 déc. 2026) et 1.4.1 (16 déc. 2026) avec leurs notes de version complètes ; `data/changelog.json` est régénéré depuis `changelog.js` (date de la 1.0.0 : 1er nov. 2026).
- **Liens de téléchargement** de toutes les versions (Seyes 1.0.0/1.1.0, Skript 1.2.0/1.2.1, Skript Draft 1.3.0 à 1.4.1) vers le dépôt `skriptapps-repos/SkriptDraft-Releases` (`RELEASES_REPO` dans `src/data.rs`).
- Toujours **non compilé** : lancer `cargo generate-lockfile && cargo check` avant de déployer.

## Version 4.6
- **Migration `supabase/migration-23.sql`, à exécuter avant le déploiement** : droits manquants sync/amis (migrations 21 et 22), `my_friends()` sans pseudo NULL, colonne `announcements.scope`.
- Contrôle à distance : 5 restrictions `feat_*` par application et route `GET /api/app/status/:slug`.
- Annonces : choix « Où afficher » et date précise de disparition.
- Badges violets « Nouveau » / « Mise à jour » pendant 3 jours.
- Ergonomie : footer « Idées », nom de l’application dans la zone Bêta-Testeur, animation « Modifier cette version », vote sans compte, restrictions sur téléphone.

## Version 4.7
- **23 applications** : ajout de **Skript Drive** (explorateur de fichiers, pas encore sorti), `data/apps.json`, `public/icons/drive.svg`, dossiers de captures.
- Les applications sans format de fichier propre s’affichent sans extension.
- Aucune migration SQL.
- **Configurations minimale et recommandée** séparées par application (`config_min` dans `data/apps.json`, formulaires distincts en admin). Exécuter `supabase/migration-25.sql`.
- `supabase/migration-24.sql` : droits manquants sur `app_configs`.
- Page Télécharger : avertissements placés avant les configurations.
- Admin > gestion d’un compte : ouverture et fermeture animées des quatre menus.


## Version 4.8
- Admin > Restrictions : recherche, et blocage une par une des fonctionnalités de Skript Draft (`data/draft-features.json`, clés `app:skript-draft:feat_x-<id>`). Skript Draft 1.5.1b1 ou plus récent les applique.
- Admin > Configurations : toutes les applications restent affichées après un enregistrement.
- Boutons Télécharger en couleur pleine.
- Aucune migration SQL.

- Admin > Restrictions : fonctionnalités rangées par application puis catégorie et sous-catégorie, recherche propre à chaque application, ouverture en fondu et glissement.
- Restriction « Centre de notifications » par application ; l'API des applications renvoie le pseudo du compte.


## Version 4.9
- Boutons à dégradé : plus de liserés roses sur les bords.
- Boutons de téléchargement identiques à celui de la dernière version (repos et survol).
- Annonces (site et applications) : Tout le monde ; Bêta-testeurs (avec modérateurs et admins) ; Modérateurs (avec admins) ; Administrateurs seuls.
- Admin > Téléchargements : nombre par version, système et type (compteurs GitHub ; secret `GITHUB_TOKEN` facultatif).
- Blocages : six fonctions du bloc Code de Skript Draft 1.5.1b4.

## Version 4.10
- **Base : appliquer `supabase/migration-26.sql`** (envoi de cours refusé à chaque fois ; votes et épinglage sur idées fermées).
- Présentation de Skript Draft mise à jour ; onglet « Aide » (FAQ rapide de l'application, avec recherche).
- Idées ouvertes / fermées (public et panel) ; panel accueil : « Idées ouvertes ».
- Changelogs : « Toute la suite », « Site internet » ou une application ; versions du site publiables depuis l'admin.
- Forum : « Toute la suite » ; accueil : bouton « Idées » ; lien Bêta-Testeur vers /beta.
- Téléchargements : une section pliable par application.
- Restrictions de Skript Draft 1.5.1 (majuscules, nouvelles fonctions).

## Version 4.11
- **Base : appliquer `supabase/migration-27.sql`** (historique des téléchargements). Secrets requis : `SUPABASE_SERVICE_ROLE_KEY`, `GITHUB_TOKEN` conseillé.
- Téléchargements : graphique (24 h, semaine, mois, an) avec filtres application, système et type.
- Nouveau déclencheur toutes les 2 heures (relevé des compteurs GitHub).
- Bugs : « Supprimer ce bug » animé. Pied de page : année automatique.
