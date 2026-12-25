//! Sonde de la touche morte du menu macOS : une frappe morte (^ puis e sur un clavier AZERTY) arrive à
//! `-[NSMenu performKeyEquivalent:]` avec des caractères vides et le drapeau du pavé numérique ; sous
//! macOS 27, AppKit lit alors une chaîne vide et lève une `NSException` qui tue l'application.
//!
//! Adapté d'Orca, `native/macos-menu-dead-key/probe-menu-dead-key.m` (licence MIT, Copyright (c) 2026
//! Lovecast Inc.).
//!
//! Une exception non rattrapée tue le processus : la frappe part donc dans un sous-processus (ce même
//! binaire relancé avec `NYRIS_DEAD_KEY_PROBE`), et le parent lit son code de sortie.

// Hors macOS, un module vide (attribut interne `cfg` du fichier).
#[path = "../src/dead_key.rs"]
mod dead_key;

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("menu_dead_key : ignoré hors macOS");
}

#[cfg(target_os = "macos")]
fn main() {
    probe::main();
}

#[cfg(target_os = "macos")]
mod probe {
    use std::ffi::CStr;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, ExitStatus};
    use std::sync::mpsc;
    use std::time::Duration;

    use objc2::encode::{Encode, Encoding};
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::{AnyClass, AnyObject, Sel};
    use objc2::{msg_send, sel};

    use crate::dead_key;

    // Le binaire de test n'embarque pas gpui : AppKit et Foundation sont liés ici.
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}

    const MODE: &str = "NYRIS_DEAD_KEY_PROBE";
    /// `NSEventTypeKeyDown`.
    const KEY_DOWN: usize = 10;
    /// `NSEventModifierFlagCommand`.
    const COMMAND: usize = 1 << 20;
    /// `NSEventModifierFlagNumericPad`.
    const NUMERIC_PAD: usize = 1 << 21;
    /// Code de touche de la frappe morte (^ sur AZERTY).
    const DEAD_KEY_CODE: u16 = 33;
    /// Code de touche de C.
    const C_KEY_CODE: u16 = 8;
    /// Code de touche de 1 sur le pavé numérique.
    const KEYPAD_1_CODE: u16 = 83;

    /// Sorties de l'enfant.
    const COPIED: i32 = 0;
    const MISMOUNTED: i32 = 2;
    const NOT_COPIED: i32 = 3;
    const NOT_INSTALLED: i32 = 4;
    /// Au-delà, l'enfant est tenu pour bloqué : il est tué et le test échoue (la CI ne reste pas
    /// suspendue).
    const CHILD_TIMEOUT: Duration = Duration::from_secs(20);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSPoint {
        x: f64,
        y: f64,
    }

    // SAFETY: même disposition que `CGPoint` (deux `CGFloat`, 64 bits sur macOS).
    unsafe impl Encode for NSPoint {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    pub fn main() {
        match std::env::var(MODE).as_deref() {
            Ok("raw") => std::process::exit(child(false)),
            Ok("guarded") => std::process::exit(child(true)),
            Ok(other) => panic!("{MODE} inconnu : {other}"),
            Err(_) => parent(),
        }
    }

    fn parent() {
        // Sans garde : seulement rapporté (plante sous macOS 27.0.1, pas sur les versions antérieures).
        let raw = run("raw");
        eprintln!("menu_dead_key : sans garde : {}", describe(raw));
        let guarded = run("guarded");
        eprintln!("menu_dead_key : avec garde : {}", describe(guarded));
        assert_eq!(
            guarded.code(),
            Some(COPIED),
            "avec la garde, la frappe morte doit passer et ⌘C comme ⌘1 du pavé atteindre leur entrée"
        );
        println!("menu_dead_key : ok");
    }

    fn run(mode: &str) -> ExitStatus {
        let exe = std::env::current_exe().expect("chemin du binaire de la sonde");
        let mut child = Command::new(exe)
            .env(MODE, mode)
            .spawn()
            .expect("lancement de la sonde");
        let pid = child.id();
        let (done, wait) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(child.wait());
        });
        let status = match wait.recv_timeout(CHILD_TIMEOUT) {
            Ok(status) => status.expect("attente de la sonde"),
            Err(_) => {
                let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
                panic!("sonde bloquée ({mode}) : tuée après {CHILD_TIMEOUT:?}");
            }
        };
        assert_ne!(
            status.code(),
            Some(MISMOUNTED),
            "sonde mal montée ({mode}) : une classe AppKit ne se résout pas"
        );
        status
    }

    fn describe(status: ExitStatus) -> String {
        match (status.code(), status.signal()) {
            (Some(COPIED), _) => "ne plante pas (⌘C et ⌘1 du pavé délivrés)".to_owned(),
            (Some(NOT_COPIED), _) => {
                "ne plante pas, mais un raccourci n'a pas atteint son entrée".to_owned()
            }
            (Some(NOT_INSTALLED), _) => "garde non posée (install() a rendu faux)".to_owned(),
            (_, Some(signal)) => format!("plante (signal {signal})"),
            (code, None) => format!("sortie inattendue {code:?}"),
        }
    }

    fn class(name: &CStr) -> Option<&'static AnyClass> {
        AnyClass::get(name)
    }

    fn string(text: &CStr) -> Retained<AnyObject> {
        let ns_string = class(c"NSString").expect("NSString");
        // SAFETY: `stringWithUTF8String:` prend une chaîne C valide terminée par un nul.
        unsafe { msg_send![ns_string, stringWithUTF8String: text.as_ptr()] }
    }

    fn key(characters: &CStr, flags: usize, code: u16) -> Retained<AnyObject> {
        let ns_event = class(c"NSEvent").expect("NSEvent");
        let characters = string(characters);
        let null: *mut AnyObject = std::ptr::null_mut();
        // SAFETY: signature de `+[NSEvent keyEventWithType:location:modifierFlags:timestamp:
        // windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:]`.
        unsafe {
            msg_send![
                ns_event,
                keyEventWithType: KEY_DOWN,
                location: NSPoint { x: 0.0, y: 0.0 },
                modifierFlags: flags,
                timestamp: 0.0f64,
                windowNumber: 0isize,
                context: null,
                characters: &*characters,
                charactersIgnoringModifiers: &*characters,
                isARepeat: false,
                keyCode: code
            ]
        }
    }

    /// Sur le fil principal (le `main` d'un test `harness = false`).
    fn child(guarded: bool) -> i32 {
        let names = [c"NSApplication", c"NSMenu", c"NSEvent", c"NSMutableArray"];
        if names.iter().any(|name| class(name).is_none()) {
            return MISMOUNTED;
        }
        // Deux fois : la seconde pose doit rendre vrai sans rien remplacer de plus.
        if guarded && !(dead_key::install() && dead_key::install()) {
            return NOT_INSTALLED;
        }
        autoreleasepool(|_| {
            let app = class(c"NSApplication").unwrap();
            let menu_class = class(c"NSMenu").unwrap();
            let array_class = class(c"NSMutableArray").unwrap();
            // SAFETY: messages AppKit documentés, envoyés sur le fil principal, types conformes.
            unsafe {
                let _: Retained<AnyObject> = msg_send![app, sharedApplication];
                let menu: Retained<AnyObject> = msg_send![menu_class, new];
                let _: () = msg_send![&menu, setAutoenablesItems: false];
                // Chaque cible : un tableau d'un élément, vidé par l'action de son entrée.
                let element = string(c"x");
                let action: Sel = sel!(removeAllObjects);
                let add = |title: &CStr, equivalent: &CStr| -> Retained<AnyObject> {
                    let target: Retained<AnyObject> =
                        msg_send![array_class, arrayWithObject: &*element];
                    let title = string(title);
                    let equivalent = string(equivalent);
                    let item: Retained<AnyObject> = msg_send![
                        &menu,
                        addItemWithTitle: &*title,
                        action: action,
                        keyEquivalent: &*equivalent
                    ];
                    let _: () = msg_send![&item, setTarget: &*target];
                    let _: () = msg_send![&item, setKeyEquivalentModifierMask: COMMAND];
                    target
                };
                let copy_target = add(c"Copy", c"c");
                // Un vrai raccourci du pavé numérique porte aussi `NUMERIC_PAD` : la garde ne doit
                // l'avaler que si ses caractères sont vides.
                let digit_target = add(c"Digit", c"1");

                let dead = key(c"", NUMERIC_PAD, DEAD_KEY_CODE);
                let _: bool = msg_send![&menu, performKeyEquivalent: &*dead];
                let dead_command = key(c"", NUMERIC_PAD | COMMAND, DEAD_KEY_CODE);
                let _: bool = msg_send![&menu, performKeyEquivalent: &*dead_command];
                let copy = key(c"c", COMMAND, C_KEY_CODE);
                let _: bool = msg_send![&menu, performKeyEquivalent: &*copy];
                let digit = key(c"1", NUMERIC_PAD | COMMAND, KEYPAD_1_CODE);
                let _: bool = msg_send![&menu, performKeyEquivalent: &*digit];

                let left: usize = msg_send![&copy_target, count];
                let left_digit: usize = msg_send![&digit_target, count];
                if left == 0 && left_digit == 0 {
                    COPIED
                } else {
                    NOT_COPIED
                }
            }
        })
    }
}
