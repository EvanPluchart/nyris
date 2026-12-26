-- Hébergeurs (J5d) : cache des résumés de PR / MR (résumés publics du dépôt, jamais de jeton ni de journal
-- de CI) et liens posés sur l'espace (`github:412`, `gitlab:45`, `linear:…`, `jira:…`). Les liens restent
-- hors de `WorkspaceRow` : l'upsert de l'espace ne les écrase jamais.
CREATE TABLE review_cache (
  provider TEXT,
  host TEXT,
  repo TEXT,
  number INTEGER,
  head_branch TEXT,
  head_sha TEXT,
  summary_json TEXT NOT NULL,             -- ReviewSummary en JSON ; `state` lu par `cache_open`
  etag TEXT,
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY (provider, host, repo, number));
ALTER TABLE workspaces ADD COLUMN linked_review TEXT;
ALTER TABLE workspaces ADD COLUMN linked_issue TEXT;
