//! Interface de Nyris : thèmes Atelier et vérification de leur contraste.

pub mod contrast;

/// Thèmes « Atelier Sombre » et « Atelier Clair », au format `ThemeSet` de gpui-kit.
pub const ATELIER_THEMES: &str = include_str!("../themes/atelier.json");
pub const DARK_THEME: &str = "Atelier Sombre";
pub const LIGHT_THEME: &str = "Atelier Clair";
