-- Git (J5) : journal des opérations pour « Annuler », notes de revue (J5b), réglages du démon qui vivent
-- app fermée, espace disque des espaces (J5e). Les trois tables par espace partent avec lui (`ON DELETE
-- CASCADE`, `PRAGMA foreign_keys = ON` posé par `db::open`) : oublier un espace ne laisse rien.
CREATE TABLE git_undo (
  id INTEGER PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  op TEXT NOT NULL,                       -- journal::OP_* (commit, amend, checkout, …)
  label TEXT NOT NULL,                    -- texte affiché
  refs_json TEXT NOT NULL,                -- [{name, before, after}]
  head_before TEXT, head_after TEXT,      -- NULL : HEAD sans commit
  snapshot_json TEXT,                     -- [{path, blob, mode, index_blob, index_mode, tracked, disk_hash}]
  created_at INTEGER NOT NULL);
CREATE INDEX git_undo_workspace ON git_undo (workspace_id, id);
CREATE TABLE review_notes (
  id TEXT PRIMARY KEY,                    -- UUIDv7
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  side TEXT NOT NULL,                     -- old | new
  line_start INTEGER NOT NULL DEFAULT 0,
  line_end INTEGER NOT NULL DEFAULT 0,    -- 0 : fichier entier (Orca)
  body TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'diff',
  state TEXT NOT NULL DEFAULT 'open',     -- open | sent | resolved
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, sent_at INTEGER);
CREATE TABLE daemon_settings (key TEXT PRIMARY KEY, json TEXT NOT NULL);
CREATE TABLE workspace_space (
  workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
  bytes INTEGER, reclaimable_bytes INTEGER, scanned_at INTEGER);
