-- Titre et couleur (nom, `tabs::TAB_COLORS`) de l'onglet qui adoptera le terminal (`TerminalCreate`
-- 8–9) ; NULL : aucun.
ALTER TABLE terminals ADD COLUMN tab_title TEXT;
ALTER TABLE terminals ADD COLUMN tab_color TEXT;
