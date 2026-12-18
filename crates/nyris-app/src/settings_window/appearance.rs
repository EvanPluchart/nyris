//! Section « Apparence » : thème Système / Clair / Sombre, comme les actions `Theme*`.

use gpui::{App, IntoElement, div, prelude::*};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use nyris_ui::ThemeChoice;

use crate::menus::{AppSettings, choose_theme};

const CHOICES: [(ThemeChoice, &str); 3] = [
    (ThemeChoice::System, "Système"),
    (ThemeChoice::Light, "Clair"),
    (ThemeChoice::Dark, "Sombre"),
];

pub fn render(cx: &App) -> impl IntoElement {
    let state = cx.global::<AppSettings>();
    let current = state.settings.theme;
    // `settings.json` invalide au lancement : on n'y écrit pas, le choix vaut pour la session.
    let unsaved = state.path.is_none();
    let muted = cx.theme().muted_foreground;
    v_flex()
        .p_6()
        .gap_4()
        .child(div().text_lg().child("Apparence"))
        .child(
            v_flex()
                .gap_2()
                .child(div().text_sm().child("Thème"))
                .child(
                    RadioGroup::vertical("theme")
                        .children(CHOICES.map(|(_, label)| {
                            Radio::new(label)
                                .label(label)
                                .accessibility_label(format!("Thème {label}"))
                        }))
                        .selected_index(CHOICES.iter().position(|(c, _)| *c == current))
                        .on_click(|ix, _, cx| choose_theme(CHOICES[*ix].0, cx)),
                ),
        )
        .when(unsaved, |section| {
            section.child(div().text_sm().text_color(muted).child(
                "settings.json est invalide : le choix vaut pour cette session, le fichier n'est pas modifié.",
            ))
        })
}
