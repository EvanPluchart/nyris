-- Dispositions nommées (`main`, `floating`), chacune sa version. La disposition unique devient `main`,
-- sa version gardée.
CREATE TABLE layouts (name TEXT PRIMARY KEY, tree TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 0);
INSERT INTO layouts (name, tree, version) SELECT 'main', tree, version FROM layout;
DROP TABLE layout;
