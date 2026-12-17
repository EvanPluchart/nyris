CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE devices (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  public_key BLOB NOT NULL,
  scopes TEXT NOT NULL,            -- liste JSON de DeviceScope
  created_at_ms INTEGER NOT NULL,
  revoked_at_ms INTEGER
);
