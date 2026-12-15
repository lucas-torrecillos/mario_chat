# Architecture — modèle de données

## 1. Principes

- **Une base PostgreSQL par service** (même instance physique) : `identity_db` (rôle `auth_service`), `community_db` (rôle `community_service`), `messaging_db` (rôle `chat_service`).
- Chaque service est propriétaire exclusif de son schéma et fait tourner ses migrations SQLx au démarrage (`sqlx::migrate!("./migrations")`).
- **Aucune clé étrangère entre bases** : les identifiants `user_id`, `community_id`, `channel_id`, `message_id` sont des UUID « étrangers » à la base, vérifiés applicativement (via appels internes ou règles métier).
- Les suppressions de communautés, salons et messages sont **logiques** (`deleted_at`), sauf les adhésions (`community_members`) qui sont supprimées physiquement.

## 2. `identity_db` (`auth_service`)

Migration : `back/auth_service/migrations/0001_init_auth.sql`.

```mermaid
erDiagram
    USERS {
        uuid id PK "DEFAULT gen_random_uuid()"
        varchar(255) email UK "NOT NULL"
        varchar(50) username UK "NOT NULL"
        text password_hash "NOT NULL"
        varchar(100) avatar_key "NOT NULL DEFAULT 'mario_default'"
        timestamptz created_at "NOT NULL DEFAULT NOW()"
        timestamptz updated_at "NOT NULL DEFAULT NOW()"
    }
    REFRESH_TOKENS {
        uuid id PK "DEFAULT gen_random_uuid()"
        uuid user_id FK "NOT NULL -> users.id ON DELETE CASCADE"
        text token_hash UK "NOT NULL (SHA-256 hex)"
        timestamptz expires_at "NOT NULL"
        timestamptz revoked_at "NULL"
        timestamptz created_at "NOT NULL DEFAULT NOW()"
    }
    USERS ||--o{ REFRESH_TOKENS : "possède"
```

Index : `idx_users_email(email)`, `idx_users_username(username)`, `idx_refresh_tokens_user_id(user_id)`, `idx_refresh_tokens_expires_at(expires_at)`.
Extension : `pgcrypto` (pour `gen_random_uuid()`).

Règles applicatives :
- `email` est normalisé en minuscules + trim avant insertion (la contrainte d'unicité PostgreSQL est sensible à la casse, mais le service normalise toujours).
- `username` est trimé ; la contrainte d'unicité est globale.
- `password_hash` est produit par `Argon2::default()` (Argon2id encode PHC avec sel aléatoire).
- Les refresh tokens ne sont jamais stockés en clair : seul le SHA-256 hexadécimal est conservé. Rotation : l'ancien est marqué `revoked_at = NOW()` et un nouveau est inséré.
- Un refresh token est valide si `revoked_at IS NULL AND expires_at > NOW()`.
- `updated_at` n'a pas de trigger : mis à jour explicitement par `UPDATE ... SET updated_at = NOW()`.

## 3. `community_db` (`community_service`)

Migration : `back/community_service/migrations/0001_init_community_schema.sql`.

Types énumérés :
- `community_role` : `owner`, `moderator`, `member`
- `channel_type` : `discussion`, `announcement`
- `channel_visibility` : `standard`, `moderator_only`

```mermaid
erDiagram
    COMMUNITIES {
        uuid id PK "DEFAULT gen_random_uuid()"
        varchar(100) name "CHECK trim length 2..100"
        text description "NOT NULL DEFAULT '' CHECK <=1000"
        varchar(64) icon_key "NOT NULL DEFAULT 'mushroom'"
        boolean is_public "NOT NULL DEFAULT TRUE"
        varchar(16) invite_code UK "NULL"
        uuid owner_id "NOT NULL (pas de FK vers identity_db)"
        timestamptz created_at "NOT NULL DEFAULT now()"
        timestamptz updated_at "NOT NULL DEFAULT now()"
        timestamptz deleted_at "NULL"
    }
    COMMUNITY_MEMBERS {
        uuid community_id PK,FK "-> communities.id ON DELETE CASCADE"
        uuid user_id PK "pas de FK vers identity_db"
        community_role role "NOT NULL DEFAULT 'member'"
        timestamptz joined_at "NOT NULL DEFAULT now()"
    }
    CHANNELS {
        uuid id PK "DEFAULT gen_random_uuid()"
        uuid community_id FK "NOT NULL -> communities.id ON DELETE CASCADE"
        varchar(64) name "CHECK regex minuscule/chiffre/tiret"
        channel_type channel_type "NOT NULL DEFAULT 'discussion'"
        channel_visibility visibility "NOT NULL DEFAULT 'standard'"
        integer position "NOT NULL DEFAULT 0"
        timestamptz created_at "NOT NULL DEFAULT now()"
        timestamptz updated_at "NOT NULL DEFAULT now()"
        timestamptz deleted_at "NULL"
    }
    COMMUNITIES ||--o{ COMMUNITY_MEMBERS : "membres"
    COMMUNITIES ||--o{ CHANNELS : "salons"
```

Index :
- `idx_communities_public_active(created_at DESC, id DESC) WHERE is_public = TRUE AND deleted_at IS NULL`
- `idx_community_members_user_id(user_id, joined_at DESC)`
- `uq_channels_community_name_active(community_id, name) WHERE deleted_at IS NULL` (unicité des noms de salons actifs)
- `idx_channels_community_order(community_id, position ASC, created_at ASC) WHERE deleted_at IS NULL`

Règles applicatives :
- Création d'une communauté dans une **transaction** : insertion de la communauté, insertion du membre `owner`, insertion du salon `general` (`discussion`, `standard`, `position=0`).
- `invite_code` : généré à la création si `is_public = false`, sous forme des 8 premiers caractères hexadécimaux majuscules d'un UUID v4. Il est nullable. Sur `main`, passer `is_public` de `true` à `false` via `PATCH /communities/{id}` **ne génère pas** de code d'invitation (écart avec la branche `objectif`, voir [`../plans/ecarts-documentation-et-dette.md`](../plans/ecarts-documentation-et-dette.md)).
- Suppression d'une communauté/salon : `UPDATE ... SET deleted_at = now()`. Les adhésions et salons ne sont pas supprimés en cascade lors d'un soft delete ; les requêtes filtrent `deleted_at IS NULL`.
- Le code d'invitation est filtré au niveau service (`resolve_invite_code`) : jamais retourné pour une communauté publique, ni pour un membre non privilégié, ni dans les listes (`allow_invite_code = false` dans `list_user_communities`).

## 4. `messaging_db` (`chat_service`)

Migrations : `back/chat_service/migrations/0001_create_messages.sql` et `0002_create_read_states.sql`.

```mermaid
erDiagram
    MESSAGES {
        uuid id PK "généré par l'application (Uuid::new_v4)"
        uuid channel_id "NOT NULL (pas de FK vers community_db)"
        uuid author_id "NOT NULL (pas de FK vers identity_db)"
        text content "NOT NULL"
        timestamptz created_at "NOT NULL DEFAULT NOW() (fourni par l'app)"
        timestamptz deleted_at "NULL (soft delete)"
    }
    READ_STATES {
        uuid user_id PK "pas de FK vers identity_db"
        uuid channel_id PK "pas de FK vers community_db"
        uuid last_read_message_id FK "NOT NULL -> messages.id"
        timestamptz updated_at "NOT NULL DEFAULT NOW()"
    }
    MESSAGES ||--o{ READ_STATES : "cible du dernier message lu"
```

Index : `idx_messages_channel_created(channel_id, created_at DESC, id DESC)`.

Points importants :
- `messages.id` est généré applicativement (`Uuid::new_v4()`) et `created_at` est fixé par l'application (`Utc::now()`), ce qui permet un ordonnancement `(created_at, id)`.
- La suppression est logique ; l'historique et le compteur de non-lus excluent `deleted_at IS NOT NULL`. `read_states.last_read_message_id` peut pointer vers un message supprimé (la FK ne l'empêche pas) ; sur `main`, `update_read_state` refuse d'utiliser un message supprimé car le service vérifie d'abord `get_message` (qui filtre `deleted_at IS NULL`).
- `read_states` a une clé primaire composite `(user_id, channel_id)` et une FK vers `messages.id` sans `ON DELETE` (aucune suppression physique de messages n'est faite).
- La mise à jour de l'état de lecture est monotone : l'upsert ne remplace la cible que si `(new.created_at, new.id) > (current.created_at, current.id)`.

## 5. Redis

Aucune migration de schéma ; Redis est utilisé comme stockage volatile et bus.

| Usage | Clé / topic | Valeur | TTL / politique |
|---|---|---|---|
| Rate limiting login | `auth:login_attempts:{email}` | compteur entier (INCR) | `EXPIRE` = `LOGIN_WINDOW_SECS` (défaut 300 s) au premier échec ; supprimé après connexion réussie |
| Présence utilisateur | `presence:{user_id}` | JSON `{"status":"ONLINE\|IDLE\|DND\|OFFLINE","updated_at":"<RFC3339>"}` | `EX` 45 s pour Online/Idle/DND ; `DEL` pour Offline |
| Événements de salon | topic Pub/Sub `channel:{channel_id}` | JSON `{"event": <RealtimeEvent>}` | publicação éphémère, écouté par `psubscribe("channel:*")` dans chaque instance de `community_service` |

Remarques :
- `Offline` n'est jamais stocké : l'absence de clé signifie Offline. `get_presence` renvoie alors `{status: "OFFLINE", updated_at: now}`.
- `heartbeat` WebSocket fait un `EXPIRE 45` si la clé existe, sinon recrée `Online` avec TTL 45.
- Les clés ne sont pas préfixées par environnement/instance ; une seule pile Redis partagée est supposée.

## 6. Relations inter-services (sans FK)

| Référence | Source | Cible | Vérification |
|---|---|---|---|
| `community_members.user_id`, `communities.owner_id` | `community_db` | `identity_db.users.id` | Aucune vérification auth→community à la création ; UUID issu du JWT validé |
| `channels.community_id` | `community_db` | `community_db.communities.id` | FK locale + contrôle `deleted_at` |
| `messages.channel_id`, `read_states.channel_id` | `messaging_db` | `community_db.channels.id` | Appel HTTP interne `GET /internal/channels/{id}/permissions/{user_id}` avant chaque opération |
| `messages.author_id`, `read_states.user_id` | `messaging_db` | `identity_db.users.id` | UUID issu du JWT, jamais vérifié contre `identity_db` |
| `read_states.last_read_message_id` | `messaging_db` | `messaging_db.messages.id` | FK locale ; vérification `channel_id` et existence côté service |

## 7. Initialisation PostgreSQL

Script unique : `infrastructure/postgres/init/01-create-databases.sh`, monté dans `/docker-entrypoint-initdb.d` et exécuté **uniquement au premier démarrage** d'un volume `postgres_data` vide.

Pour chaque triplet (base, rôle, mot de passe) il :
1. crée le rôle LOGIN s'il n'existe pas ;
2. crée la base possédée par ce rôle s'il n'existe pas ;
3. dans la base : `CREATE EXTENSION IF NOT EXISTS "pgcrypto"`, `REVOKE ALL ON SCHEMA public FROM PUBLIC`, `GRANT ALL ON SCHEMA public TO <rôle>`.

Attention opérationnelle : les identifiants sont interpolés dans du SQL shell ; utiliser des mots de passe sans caractères spéciaux SQL ou adapter le script pour un déploiement réel. Changer les mots de passe dans `.env` après création du volume ne les met pas à jour dans PostgreSQL.
