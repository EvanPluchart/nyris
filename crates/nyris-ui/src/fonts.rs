//! Polices embarquées : Geist et JetBrains Mono (OFL-1.1).

use std::borrow::Cow;

use gpui_kit::App;

const FONTS: [&[u8]; 8] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Medium.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../fonts/JetBrainsMono-BoldItalic.ttf"),
];

/// Enregistre les polices ; une erreur est loggée, jamais fatale (repli sur les polices système).
pub(crate) fn register(cx: &mut App) {
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        tracing::error!("polices embarquées non chargées : {err:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::FONTS;
    use ttf_parser::{Face, name_id};

    /// Remplace un test du système de texte (celui des tests de gpui ne charge aucune police) : la
    /// liste embarquée, lue dans la table `name` et les métriques de chaque fichier.
    #[test]
    fn terminal_fonts_registered() {
        let mut got: Vec<(String, u16, bool)> = FONTS
            .iter()
            .map(|bytes| {
                let face = Face::parse(bytes, 0).expect("police lisible");
                let family = |id| {
                    face.names()
                        .into_iter()
                        .find(|n| n.name_id == id && n.is_unicode())
                        .and_then(|n| n.to_string())
                };
                let family = family(name_id::TYPOGRAPHIC_FAMILY)
                    .or_else(|| family(name_id::FAMILY))
                    .expect("nom de famille");
                (family, face.weight().to_number(), face.is_italic())
            })
            .collect();
        got.sort();
        let want = [
            ("Geist", 400, false),
            ("Geist", 500, false),
            ("Geist", 600, false),
            ("JetBrains Mono", 400, false),
            ("JetBrains Mono", 400, true),
            ("JetBrains Mono", 500, false),
            ("JetBrains Mono", 700, false),
            ("JetBrains Mono", 700, true),
        ]
        .map(|(f, w, i)| (f.to_string(), w, i));
        assert_eq!(got, want);
    }
}
