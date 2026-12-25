-- Projets, groupes, emplacements (checkouts) et espaces de travail. Aucune contrainte CHECK sur les
-- valeurs d'énumération : une version suivante en ajoutera sans migration. Les clés étrangères ne
-- s'appliquent que sur une connexion `PRAGMA foreign_keys = ON` (posé par `db::open`).
CREATE TABLE project_groups (
  id TEXT PRIMARY KEY, name TEXT NOT NULL,
  parent_group_id TEXT REFERENCES project_groups(id) ON DELETE SET NULL,
  path TEXT,                              -- groupe adossé à un dossier
  created_from TEXT NOT NULL,             -- manual | folder-scan | orca
  rank REAL,                              -- NULL : devant les autres (Orca rootProjectOrder absent)
  tab_order INTEGER NOT NULL DEFAULT 0,   -- départage (Orca tabOrder)
  collapsed INTEGER NOT NULL DEFAULT 0, color TEXT, hook_settings_json TEXT,
  orca_id TEXT UNIQUE, imported_at INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL,   -- git | folder
  badge_color TEXT NOT NULL, icon_json TEXT,
  group_id TEXT REFERENCES project_groups(id) ON DELETE SET NULL,
  group_rank REAL,                        -- rang dans le groupe, ou à la racine sans groupe
  hidden_at INTEGER, external_visibility TEXT NOT NULL DEFAULT 'hide', agent_trust TEXT,
  orca_id TEXT UNIQUE,                    -- Repo.id d'Orca
  orca_project_id TEXT,                   -- Project.id d'Orca (github:…, git:…, repo:…)
  imported_at INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE checkouts (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  host_id TEXT NOT NULL, path TEXT NOT NULL,
  setup_state TEXT NOT NULL DEFAULT 'ready', setup_method TEXT NOT NULL,
  base_ref TEXT, worktree_root TEXT, git_username TEXT,
  hook_settings_json TEXT NOT NULL DEFAULT '{}', shown_external_paths_json TEXT NOT NULL DEFAULT '[]',
  UNIQUE (project_id, host_id), UNIQUE (host_id, path));
CREATE TABLE workspaces (
  id TEXT PRIMARY KEY,
  checkout_id TEXT REFERENCES checkouts(id) ON DELETE CASCADE,
  group_id TEXT REFERENCES project_groups(id) ON DELETE CASCADE,
  path TEXT NOT NULL, kind TEXT NOT NULL,  -- main | worktree | folder
  instance_id TEXT NOT NULL, origin TEXT NOT NULL,   -- nyris | orca | external
  display_name TEXT, display_name_pinned INTEGER NOT NULL DEFAULT 0, comment TEXT NOT NULL DEFAULT '',
  pinned INTEGER NOT NULL DEFAULT 0, unread INTEGER NOT NULL DEFAULT 0, status TEXT,
  manual_order REAL, sort_order INTEGER NOT NULL DEFAULT 0,   -- Orca manualOrder, sortOrder
  last_activity_at INTEGER NOT NULL, created_at INTEGER NOT NULL, base_ref TEXT,
  preserve_branch INTEGER NOT NULL DEFAULT 0,
  parent_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL, parent_instance_id TEXT,
  links_json TEXT NOT NULL DEFAULT '[]', gone_at INTEGER, extra_json TEXT NOT NULL DEFAULT '{}',
  orca_id TEXT UNIQUE, imported_at INTEGER,
  CHECK ((checkout_id IS NULL) <> (group_id IS NULL)));
CREATE UNIQUE INDEX workspaces_live_path ON workspaces (checkout_id, path)
  WHERE kind <> 'folder' AND gone_at IS NULL;
ALTER TABLE terminals ADD COLUMN workspace_id TEXT;
