//! Régions de la fenêtre principale, parcourues par F6 / Maj-F6.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Sidebar,
    /// Barre d'onglets de l'espace affiché ; sautée quand elle est masquée.
    Tabs,
    Main,
    /// Barre de droite ; sautée quand elle est fermée ou absente.
    RightBar,
    StatusBar,
}

impl Region {
    pub const ALL: [Region; 5] = [
        Region::Sidebar,
        Region::Tabs,
        Region::Main,
        Region::RightBar,
        Region::StatusBar,
    ];

    /// La suivante, en boucle : barre de gauche → onglets → zone principale → barre de droite →
    /// barre d'état → barre de gauche.
    pub fn next(self) -> Region {
        match self {
            Region::Sidebar => Region::Tabs,
            Region::Tabs => Region::Main,
            Region::Main => Region::RightBar,
            Region::RightBar => Region::StatusBar,
            Region::StatusBar => Region::Sidebar,
        }
    }

    pub fn prev(self) -> Region {
        match self {
            Region::Sidebar => Region::StatusBar,
            Region::Tabs => Region::Sidebar,
            Region::Main => Region::Tabs,
            Region::RightBar => Region::Main,
            Region::StatusBar => Region::RightBar,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_cycle() {
        let mut region = Region::Sidebar;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(region);
            region = region.next();
        }
        assert_eq!(seen, Region::ALL);
        assert_eq!(region, Region::Sidebar);
        for r in Region::ALL {
            assert_eq!(r.next().prev(), r);
        }
        assert_eq!(Region::Sidebar.prev(), Region::StatusBar);
        assert_eq!(Region::Main.prev(), Region::Tabs);
        assert_eq!(Region::RightBar.prev(), Region::Main);
        assert_eq!(Region::StatusBar.prev(), Region::RightBar);
    }
}
