//! Git de J5 : exécuteur, files d'admission (spec J5 §5.2).

pub(crate) mod admission;
// ponytail: sans appelant hors des tests jusqu'aux tâches 3 à 7 de J5a, qui le consomment ; retirer alors.
#[allow(dead_code)]
pub(crate) mod exec;

use std::sync::LazyLock;

use admission::Admission;

/// Admission de tous les git de J5 du démon.
pub(crate) fn admission() -> &'static Admission {
    static ADMISSION: LazyLock<Admission> = LazyLock::new(Admission::default);
    &ADMISSION
}
