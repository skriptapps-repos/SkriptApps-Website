# Passage de Vercel à Cloudflare Workers

## Fichiers
- Remplace ceux de l'archive dans ton projet, puis **supprime** `api/handler.rs` et `vercel.json`.
- Ajoute `build/` et `node_modules/` à ton `.gitignore`.

## Variables (Workers → ton Worker → Settings → Variables and Secrets)
Mêmes noms que sur Vercel :
- `NEXT_PUBLIC_SUPABASE_URL` et `NEXT_PUBLIC_SUPABASE_ANON_KEY` : type « Text ».
- `SUPABASE_SERVICE_ROLE_KEY`, `CRON_SECRET` et les autres secrets : type « Secret ».
- `TURN_KEY_ID` et `TURN_KEY_API_TOKEN` : **facultatifs**. Sans eux, QuickDrop envoie en liaison directe (STUN gratuit), sans relais.

## Déploiement
Cloudflare → Workers & Pages → Create → Import a repository (GitHub). Commande de déploiement : `npx wrangler deploy` (Rust est installé par le build, la première compilation dure plusieurs minutes).
Le fichier `wrangler.toml` compile le site en WebAssembly, sert `public/` et programme la tâche keep-alive (tous les 4 jours à 10 h UTC).

## À faire ensuite
- Ouvre l'adresse `*.workers.dev` fournie et teste avant de toucher au domaine.
- Supabase → Authentication → URL Configuration : ajoute la nouvelle adresse (Site URL et Redirect URLs).
- Domaine : Worker → Settings → Domains & Routes.

