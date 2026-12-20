-- Repères de l'intégration au shell (OSC 133), relus au démarrage du démon.
ALTER TABLE terminals ADD COLUMN shell_ready INTEGER NOT NULL DEFAULT 0;
ALTER TABLE terminals ADD COLUMN last_output TEXT;
ALTER TABLE terminals ADD COLUMN last_exit_code INTEGER;
ALTER TABLE terminals ADD COLUMN last_phase INTEGER;   -- `CommandPhase`
ALTER TABLE terminals ADD COLUMN last_truncated INTEGER NOT NULL DEFAULT 0;
