# ADR-004 — Passerelle unique Traefik

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

L'application expose plusieurs services HTTP, un endpoint WebSocket et une SPA Angular. Le navigateur ne doit connaître qu'une seule origine (`http://localhost:8080` en local) pour éviter les problèmes de CORS et masquer la topologie interne. Il faut aussi router les requêtes `/api/channels/{id}/messages*` vers `chat_service` sans capturer les autres routes `/api/channels/*` destinées à `community_service`.

## Décision

- Déployer **Traefik v3.2** comme unique passerelle HTTP sur l'entrypoint `web` (:80 conteneur, publié sur `8080`).
- Configurer les routers dans un **fichier dynamique** (`infrastructure/traefik/dynamic/routes.yaml`) lu par le provider `file` :
  - `auth-api` (priorité 100) : `/api/auth` ou `/api/users/` → `auth_service:8081`, middleware `stripPrefix /api` ;
  - `chat-messages-api` (priorité **200**) : regex `^/api/channels/[^/]+/(messages|read-state|unread-count)(/|$)` → `chat_service:8083`, `stripPrefix /api` ;
  - `community-api` (priorité 100) : `/api/communities`, `/api/channels`, `/api/invites` → `community_service:8082`, `stripPrefix /api` ;
  - `community-ws` (priorité 150) : `/ws` → `community_service:8082`, **sans** `stripPrefix` ;
  - `frontend` (priorité 1) : `/` → `frontend:80`, sans middleware.
- Router la SPA par nginx avec repli `try_files $uri $uri/ /index.html`.
- Laisser le dashboard Traefik activé (`api.dashboard: true`, `api.insecure: true`) et publié sur `8090` via `TRAEFIK_DASHBOARD_PORT` sur `main`.

## Alternatives envisagées

- **nginx comme reverse proxy unique** : déjà utilisé pour la SPA, mais la configuration dynamique et les métriques sont moins riches ; Traefik a été retenu pour l'intégration Docker et le tableau de bord.
- **Routage par labels Docker** : plus idiomatique Traefik, mais le fichier YAML dynamique a été préféré pour la lisibilité et la revue.
- **Une seule route `/api` vers un agrégateur** : ajoute un composant et un point de défaillance inutiles.
- **Exposer chaque service directement** : problèmes CORS, URL multiples côté front et surface d'attaque accrue.

## Conséquences

### Positives

- Une seule origine publique ; le frontend utilise des URL relatives `/api` et l'origine courante pour `/ws`.
- La priorité 200 permet de séparer proprement les routes chat et communauté, toutes deux sous `/api/channels`.
- Le préfixe `/api` est retiré pour les services, qui restent utilisables en direct sur leurs routes natives.

### Négatives / risques

- **Dashboard non protégé sur `main`** : `api.insecure: true` et port `8090` exposé sur l'hôte, sans authentification. `objectif` corrige avec `api.insecure: false` et un router `Host(dashboard.localhost)` + `basicAuth` (`users.htpasswd`).
- **Règle `auth-api` sensible au slash final** : `PathPrefix(/api/users/)` ne matche pas `/api/users` (sans slash). Les routes actuelles `/users/me` et `/users/{uuid}` passent, mais une future route `/api/users` serait mal routée.
- **Routage chat par regex fragile** : toute nouvelle route de `chat_service` doit être ajoutée à la regex et au routeur de priorité 200, sinon elle tombe vers `community_service`.
- **Aucun TLS** ni redirection HTTPS dans la configuration locale ; à ajouter pour un déploiement réel.
- `objectif` restreint aussi l'exposition réseau (seule la passerelle est publiée ; Postgres/Redis sur `127.0.0.1` ; services non publiés), ce qui n'est pas le cas sur `main`.
