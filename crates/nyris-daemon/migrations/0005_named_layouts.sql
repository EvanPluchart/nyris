-- Dispositions nommées (`main`, `floating`), chacune sa version. La disposition unique est copiée sous
-- `main`, sa version gardée. L'ancienne table reste, figée : un démon plus ancien relancé sur cette base
-- y lit encore la principale telle qu'elle était à la migration, au lieu d'échouer.
CREATE TABLE layouts (name TEXT NOT NULL PRIMARY KEY, tree TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 0);
INSERT INTO layouts (name, tree, version) SELECT 'main', tree, version FROM layout;
