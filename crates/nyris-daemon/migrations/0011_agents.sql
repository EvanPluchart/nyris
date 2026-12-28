-- Agents (J6, spec §5.17) : une seule migration pour tout J6, posée par J6a ; J6b à J6e n'en ajoutent pas.
-- Aucun secret : ni jeton, ni invite, ni code en clair (empreintes seulement). `0010` est à J5d.

-- Sessions d'agents (J6b, J6e ; J7 pour le chat, `terminal_id` NULL).
CREATE TABLE agent_sessions (
  id TEXT PRIMARY KEY,
  terminal_id TEXT,                       -- NULL : session de chat de J7, sans terminal
  workspace_id TEXT,
  agent TEXT NOT NULL,                    -- identifiant du catalogue
  session_id TEXT NOT NULL,               -- identifiant chez le fournisseur
  transcript_path TEXT,
  cwd TEXT NOT NULL,
  account_id TEXT,
  model TEXT, effort TEXT, permission_mode TEXT, -- choisis au lancement par Nyris
  title TEXT,
  state TEXT NOT NULL,
  started_at INTEGER NOT NULL, last_event_at INTEGER NOT NULL,
  last_session_end_reason TEXT,
  ended_at INTEGER, end_reason TEXT,
  resumed_at INTEGER, resume_count INTEGER NOT NULL DEFAULT 0);
CREATE INDEX agent_sessions_terminal ON agent_sessions (terminal_id, ended_at);

-- Lignes écrites par un agent (attribution, J6e) : 64 premiers bits du SHA-256 de la ligne, rangés signés.
-- Effacées avec leur espace.
CREATE TABLE agent_lines (
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  path TEXT NOT NULL,                     -- relatif au dossier de l'espace
  hash INTEGER NOT NULL,
  agent TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (workspace_id, path, hash));
CREATE INDEX agent_lines_age ON agent_lines (workspace_id, at);

-- Textes générés (J6e).
CREATE TABLE agent_generated (
  key TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, created_at INTEGER NOT NULL);

-- Comptes (J6d) : `home` est le dossier de configuration isolé du compte, jamais un identifiant.
CREATE TABLE agent_accounts (
  id TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  label TEXT NOT NULL,
  home TEXT NOT NULL,
  position INTEGER NOT NULL,
  paused INTEGER NOT NULL DEFAULT 0,
  is_default INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL);

-- Limites d'usage (J6d).
CREATE TABLE usage_readings (
  provider TEXT NOT NULL, account_id TEXT NOT NULL, window TEXT NOT NULL,
  used_percent REAL, resets_at INTEGER,
  observed_at INTEGER NOT NULL,
  source TEXT NOT NULL,
  PRIMARY KEY (provider, account_id, window));

-- Transcriptions lues pour les statistiques (J6d) ; colonnes de session pour la découverte de J6e.
CREATE TABLE usage_scan (
  path TEXT PRIMARY KEY,
  size INTEGER, mtime INTEGER, offset INTEGER,
  bad_lines INTEGER NOT NULL DEFAULT 0,
  provider TEXT, account_id TEXT, session_id TEXT, cwd TEXT, started_at INTEGER, title TEXT);
CREATE INDEX usage_scan_cwd ON usage_scan (cwd);

-- Dédoublonnage des entrées d'usage entre fichiers (J6d ; Orca `claude-usage/scanner.ts`).
-- Colonnes de clé `NOT NULL` (une clé SQLite admet sinon des NULL tous distincts) ; compte par défaut : ''.
CREATE TABLE usage_keys (
  provider TEXT NOT NULL, account_id TEXT NOT NULL, key TEXT NOT NULL,
  path TEXT, day TEXT, model TEXT,
  input INTEGER, output INTEGER, cache_read INTEGER, cache_write INTEGER,
  PRIMARY KEY (provider, account_id, key));

-- Agrégats par jour (J6d).
CREATE TABLE usage_daily (
  day TEXT NOT NULL, provider TEXT NOT NULL, account_id TEXT NOT NULL, model TEXT NOT NULL,
  input INTEGER, output INTEGER, cache_read INTEGER, cache_write INTEGER, cost_micros INTEGER,
  PRIMARY KEY (day, provider, account_id, model));

-- Sourdine des notifications par espace (J6c).
ALTER TABLE workspaces ADD COLUMN muted INTEGER NOT NULL DEFAULT 0;
-- SHA-256 du jeton d'agent du shell vivant du terminal (J6a, §5.3) ; NULL : aucun.
ALTER TABLE terminals ADD COLUMN agent_token_hash BLOB;
