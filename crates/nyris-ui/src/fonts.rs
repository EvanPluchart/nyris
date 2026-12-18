//! Polices embarquées : Geist et JetBrains Mono (OFL-1.1).

use std::borrow::Cow;

use gpui_kit::App;

const FONTS: [&[u8]; 5] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Medium.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
];

/// Enregistre les polices ; une erreur est loggée, jamais fatale (repli sur les polices système).
pub(crate) fn register(cx: &mut App) {
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        tracing::error!("polices embarquées non chargées : {err:#}");
    }
}
