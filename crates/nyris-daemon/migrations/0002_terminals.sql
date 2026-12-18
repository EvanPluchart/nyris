CREATE TABLE terminals (
  id TEXT PRIMARY KEY,
  cwd TEXT,
  background INTEGER,
  created_at INTEGER,              -- ms depuis l'époque Unix
  exited_at INTEGER NULL,
  exit_code INTEGER NULL
);
CREATE TABLE layout (id INTEGER PRIMARY KEY CHECK (id = 1), tree TEXT NOT NULL);
