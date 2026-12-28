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
        GitBranch,
        // Pastille d'agent (J6a) : « travaille », puis les motifs d'un `blocked`.
        Activity,
        Lock,
        Key,
        CircleQuestionMark,
        // Barre d'onglets (J4) : épingle, fermeture, onglet de fenêtre.
        Pin,
        X,
        AppWindow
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

    /// Les `.rs` sous `dir`, récursivement.
    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// Une icône hors du jeu par défaut de gpui-kit et de `NyrisIcons` ne dessine rien, sans
    /// erreur ni journal en release : chaque `IconName::Nom` écrit dans l'app doit être servi.
    #[test]
    fn every_icon_used_in_the_app_is_served() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        for krate in ["nyris-app", "nyris-ui"] {
            rust_files(&crates.join(krate).join("src"), &mut files);
        }
        let mut names = std::collections::BTreeSet::new();
        for file in &files {
            let source = std::fs::read_to_string(file).unwrap();
            for (at, _) in source.match_indices("IconName::") {
                let rest = &source[at + "IconName::".len()..];
                let end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(rest.len());
                names.insert(rest[..end].to_owned());
            }
        }
        assert!(
            !names.is_empty(),
            "aucun `IconName::` trouvé : sources mal localisées"
        );
        // Un nom qui n'est pas une variante (la constante `ALL`) est ignoré ; une faute de
        // frappe d'une vraie variante ne compilerait pas.
        let missing: Vec<_> = IconName::ALL
            .iter()
            .filter(|icon| names.contains(&format!("{icon:?}")))
            .filter(|icon| NyrisAssets.load(&icon.path()).unwrap().is_none())
            .map(|icon| format!("{icon:?}"))
            .collect();
        assert!(
            missing.is_empty(),
            "icônes non servies par `NyrisAssets` (à ajouter à `NyrisIcons`) : {missing:?}"
        );
    }
}
