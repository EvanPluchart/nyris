#![cfg(target_os = "macos")]
//! Garde de la touche morte du menu macOS. Une frappe morte (^ puis e sur un clavier AZERTY) arrive à
//! `-[NSMenu performKeyEquivalent:]` avec des caractères vides et le drapeau du pavé numérique ; sous
//! macOS 27, AppKit lit alors une chaîne vide et lève une `NSException` qui tue l'application.
//!
//! Adapté d'Orca, `native/macos-menu-dead-key/menu-dead-key.m` (licence MIT, Copyright (c) 2026
//! Lovecast Inc.). Sans condition de version, contrairement à Orca : une frappe dont
//! `charactersIgnoringModifiers` est vide ne correspond à aucun équivalent de menu, sur aucune version.

use std::sync::OnceLock;

use objc2::encode::Encode;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{MainThreadMarker, msg_send, sel};

type PerformKeyEquivalent =
    unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> Bool;

/// `NSEventTypeKeyDown`.
const KEY_DOWN: usize = 10;
/// `NSEventModifierFlagNumericPad`.
const NUMERIC_PAD: usize = 1 << 21;

/// L'implémentation d'AppKit, gardée avant le remplacement.
static ORIGINAL: OnceLock<PerformKeyEquivalent> = OnceLock::new();

/// Remplace une fois `-[NSMenu performKeyEquivalent:]`. Vrai si la garde est posée (ou l'était déjà) ;
/// faux hors du fil principal ou si la méthode n'a pas la forme attendue.
pub fn install() -> bool {
    if ORIGINAL.get().is_some() {
        return true;
    }
    if MainThreadMarker::new().is_none() {
        return false;
    }
    let Some(menu) = AnyClass::get(c"NSMenu") else {
        return false;
    };
    let Some(method) = menu.instance_method(sel!(performKeyEquivalent:)) else {
        return false;
    };
    let returns_bool = method
        .return_type()
        .to_str()
        .is_ok_and(|encoding| Bool::ENCODING.equivalent_to_str(encoding));
    if method.arguments_count() != 3 || !returns_bool {
        return false;
    }
    // SAFETY: forme vérifiée ci-dessus : (id, SEL, NSEvent *) -> BOOL.
    let original =
        unsafe { std::mem::transmute::<Imp, PerformKeyEquivalent>(method.implementation()) };
    // Fil principal seulement : rien ne pose `ORIGINAL` entre la lecture du début et ici.
    let _ = ORIGINAL.set(original);
    // SAFETY: même signature que l'originale ; `ORIGINAL` est posé avant que la garde ne serve.
    unsafe {
        method.set_implementation(std::mem::transmute::<PerformKeyEquivalent, Imp>(guarded));
    }
    true
}

unsafe extern "C-unwind" fn guarded(menu: *mut AnyObject, cmd: Sel, event: *mut AnyObject) -> Bool {
    // SAFETY: AppKit passe un `NSEvent` valide ou nil.
    if let Some(event) = unsafe { event.as_ref() }
        && is_dead_key(event)
    {
        return Bool::NO;
    }
    match ORIGINAL.get() {
        // SAFETY: l'implémentation d'AppKit, appelée avec ses propres arguments.
        Some(original) => unsafe { original(menu, cmd, event) },
        None => Bool::NO,
    }
}

/// Dans cet ordre : `charactersIgnoringModifiers` lève une exception sur un événement qui n'est pas
/// une frappe (FlagsChanged, par exemple).
fn is_dead_key(event: &AnyObject) -> bool {
    // SAFETY: propriétés documentées de `NSEvent`.
    unsafe {
        let kind: usize = msg_send![event, type];
        if kind != KEY_DOWN {
            return false;
        }
        let flags: usize = msg_send![event, modifierFlags];
        if flags & NUMERIC_PAD == 0 {
            return false;
        }
        let characters: Option<Retained<AnyObject>> = msg_send![event, charactersIgnoringModifiers];
        let length: usize = characters.map_or(0, |characters| msg_send![&characters, length]);
        length == 0
    }
}
