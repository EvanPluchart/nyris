-- Worktrees et scripts (J3c) : scripts approuvés par empreinte, noms d'espaces retirés, confiance
-- « toujours » d'un emplacement, setup de chaque espace.
CREATE TABLE hook_trust (
  checkout_id TEXT NOT NULL REFERENCES checkouts(id) ON DELETE CASCADE,
  file TEXT NOT NULL,
  kind TEXT NOT NULL,                     -- setup | archive | commands
  hash TEXT NOT NULL,
  approved_at INTEGER NOT NULL,
  PRIMARY KEY (checkout_id, file, kind, hash));
CREATE TABLE retired_names (
  checkout_id TEXT PRIMARY KEY REFERENCES checkouts(id) ON DELETE CASCADE,
  names_json TEXT NOT NULL DEFAULT '[]',
  exhausted_tiers INTEGER NOT NULL DEFAULT 0);
ALTER TABLE checkouts ADD COLUMN always_trusted_at INTEGER;
ALTER TABLE workspaces ADD COLUMN setup_state TEXT NOT NULL DEFAULT '';  -- '' | running | succeeded | failed
ALTER TABLE workspaces ADD COLUMN setup_terminal_id TEXT;
