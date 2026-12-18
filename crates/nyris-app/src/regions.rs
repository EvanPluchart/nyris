//! Régions de la fenêtre principale, parcourues par F6 / Maj-F6.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Sidebar,
    Main,
    StatusBar,
}

impl Region {
    pub const ALL: [Region; 3] = [Region::Sidebar, Region::Main, Region::StatusBar];

    /// La suivante, en boucle : barre de gauche → zone principale → barre d'état → barre de gauche.
    pub fn next(self) -> Region {
        match self {
            Region::Sidebar => Region::Main,
            Region::Main => Region::StatusBar,
            Region::StatusBar => Region::Sidebar,
        }
    }

    pub fn prev(self) -> Region {
        match self {
            Region::Sidebar => Region::StatusBar,
            Region::Main => Region::Sidebar,
            Region::StatusBar => Region::Main,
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
        for _ in 0..3 {
            seen.push(region);
            region = region.next();
        }
        assert_eq!(seen, Region::ALL);
        assert_eq!(region, Region::Sidebar);
        for r in Region::ALL {
            assert_eq!(r.next().prev(), r);
        }
        assert_eq!(Region::Sidebar.prev(), Region::StatusBar);
    }
}
