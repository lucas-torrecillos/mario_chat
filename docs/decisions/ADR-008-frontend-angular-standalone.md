# ADR-008 — Frontend Angular standalone avec signals

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Le frontend doit offrir inscription/connexion, profil, gestion des communautés/salons et chat temps réel. L'équipe voulait une application Angular moderne, sans surcharge de state management, facile à construire en image nginx statique et servie derrière Traefik.

## Décision

- Utiliser **Angular 22.3** en mode **standalone** (pas de `NgModule`), bootstrap via `bootstrapApplication` et `app.config.ts` :
  - `provideRouter(routes)` ;
  - `provideHttpClient(withInterceptors([authInterceptor]))` ;
  - `provideBrowserGlobalErrorListeners()`.
- Gérer l'état local avec les **signals** (`signal`, `computed`, `effect`, `input.required`, `output`, `model`) et l'injection par `inject()`, sans NgRx ni bibliothèque de composants.
- Définir les routes : `/login`, `/register`, `/profile` (gardée), `/chat` (gardée), wildcard → `/login` ; `authGuard` vérifie `isAuthenticated()` ou recharge `/users/me` si un access token existe.
- Stocker les jetons dans `localStorage` (`mario_access_token`, `mario_refresh_token`) et gérer le 401 via un **intercepteur fonctionnel** :
  - ajout du header `Authorization: Bearer` hors `/auth/login`, `/auth/register`, `/auth/refresh` ;
  - un seul refresh à la fois (`isRefreshing` + `BehaviorSubject<string | null>`), les requêtes concurrentes attendent le nouveau jeton puis sont rejouées ;
  - en cas d'échec du refresh, session effacée.
- Utiliser `fetch`/`HttpClient` pour les API REST et le **WebSocket natif** dans `RealtimeService` (`HELLO` → `IDENTIFY` → `READY`, `SUBSCRIBE`/`UNSUBSCRIBE`, `HEARTBEAT`, `DISPATCH`).
- Servir le build de production via nginx avec repli SPA (`try_files ... /index.html`). En développement, `ng serve --proxy-config proxy.conf.json` redirige `/api` et `/ws` vers `localhost:8080`.

## Alternatives envisagées

- **Angular avec NgModules** : plus classique mais plus verbeux et en voie de dépréciation.
- **NgRx / Signals store** : utile pour un état complexe, mais disproportionné pour une seule zone chat ; les signals suffisent.
- **React/Vue** : l'équipe avait déjà choisi Angular et l'écosystème TypeScript.
- **SSR Angular** : inutile pour une application authentifiée temps réel servie en SPA.

## Conséquences

### Positives

- Code concis, colocalisation template/styles, API réactive moderne.
- Le build statique est léger et nginx n'a pas de proxy API à gérer (tout passe par Traefik).
- L'intercepteur mutualise le rafraîchissement des jetons et évite les tempêtes de refresh.

### Négatives / risques

- **Pas de state management centralisé** : `ChatComponent` concentre une grande partie de la logique (plus de 1 000 lignes TS) avec de nombreux signals, minuteurs et requêtes concurrentes.
- **Polling** : non-lus et présences sont rafraîchis toutes les 10 s (`setInterval`) au lieu d'événements temps réel.
- **Tests quasi inexistants** : une seule spec générée (`app.spec.ts`, obsolète car elle attend encore « Hello, front ») ; aucune spec de composant/service sur `main`.
- **`localStorage`** : voir ADR-003, vulnérable au XSS.
- **Doublon de type** : `UpdateChannelRequest` existe à la fois comme classe vide dans `community.model.ts` et interface complète dans `chat.model.ts`.
- **Profil en lecture seule sur `main`** : aucun formulaire de modification du pseudo/avatar alors que l'API `PATCH /users/me` existe.
- Sur `objectif`, le frontend est refondu autour d'un `WorkspaceComponent` (`/app`), d'un helper `apiError`, d'un cache `UserService` et d'un `environment.production.ts`, avec préfixe `/communities/mine` — changement non fusionné à intégrer avec précaution (voir RFC-005).
