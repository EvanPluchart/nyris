-- Version de la disposition, +1 à chaque écriture : une écriture fondée sur une version périmée est
-- refusée (`conflict`).
ALTER TABLE layout ADD COLUMN version INTEGER NOT NULL DEFAULT 0;
