//! Source d'assets de Nyris : marque, icônes Lucide choisies, puis icônes des composants.

use std::borrow::Cow;

use gpui_kit::assets::Assets;
use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    NyrisIcons,
    [
        Folder,
        FolderOpen,
        Bot,
        Terminal,
        Settings,
        Search,
        Keyboard,
        RefreshCw,
        CircleAlert,
        PanelLeft,
        // Jeu d'icônes des projets (J3d), hors sélection par défaut de gpui-kit.
        CodeXml,
        Package,
        Database,
        Server,
        Layers,
        Braces,
        Rocket,
        Wrench,
        Briefcase,
        Sparkles,
        // Bande de la barre de droite (J5).
        GitBranch
    ]
);

/// Chemin de la marque Nyris monochrome.
pub const MARK_PATH: &str = "icons/nyris/mark.svg";
const MARK: &[u8] = include_bytes!("../../../assets/brand/nyris-mark-mono.svg");

/// À passer à `Application::with_assets`.
pub struct NyrisAssets;

impl AssetSource for NyrisAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == MARK_PATH {
            return Ok(Some(Cow::Borrowed(MARK)));
        }
        if let Some(bytes) = NyrisIcons.load(path)? {
            return Ok(Some(bytes));
        }
        // `Assets` répond `Err` à un chemin inconnu : c'est une absence, pas une erreur.
        Ok(Assets.load(path).unwrap_or(None))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(NyrisIcons.list(path)?);
        if MARK_PATH.starts_with(path) {
            paths.push(MARK_PATH.into());
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::assets::IconName;

    #[test]
    fn assets_serve_mark_and_icons() {
        let mark = NyrisAssets.load(MARK_PATH).unwrap().expect("marque servie");
        assert!(!mark.is_empty());
        assert!(
            NyrisAssets
                .load(&IconName::Terminal.path())
                .unwrap()
                .is_some()
        );
        // Icône des composants (sélection par défaut de gpui-kit).
        assert!(NyrisAssets.load(&IconName::Check.path()).unwrap().is_some());
        assert!(NyrisAssets.load("icons/absent.svg").unwrap().is_none());
    }
}
