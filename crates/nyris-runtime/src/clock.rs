//! Heure locale sans base de fuseaux embarquée : le décalage vient du système (`localtime_r`).

/// Décalage de l'heure locale sur UTC à l'instant `t` (secondes Unix), en secondes ; `None` hors Unix
/// ou si le système ne sait pas le dire (l'appelant montre alors l'heure UTC, et le dit).
#[cfg(unix)]
pub fn utc_offset(t: i64) -> Option<i64> {
    let t = libc::time_t::try_from(t).ok()?;
    // SAFETY : `tm` est un agrégat d'entiers (et d'un pointeur nul), valide tout à zéro ; `localtime_r`
    // n'écrit que dans `tm`, qui vit jusqu'à la fin de la fonction.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let done = unsafe { libc::localtime_r(&t, &mut tm) };
    // `c_long` : 32 bits sur une cible 32 bits.
    #[allow(clippy::useless_conversion)]
    (!done.is_null()).then(|| i64::from(tm.tm_gmtoff))
}

/// Décalage de l'heure locale : inconnu hors Unix (l'heure est montrée en UTC).
// ponytail: UTC sous Windows ; `GetTimeZoneInformation` demanderait une fonction de plus de `windows-sys`.
#[cfg(not(unix))]
pub fn utc_offset(_: i64) -> Option<i64> {
    None
}

#[cfg(test)]
mod tests {
    /// Un fuseau réel décale de moins d'un jour.
    #[cfg(unix)]
    #[test]
    fn offset_known_and_bounded() {
        let off = super::utc_offset(1_800_000_000).expect("décalage du système");
        assert!(off.abs() < 86_400, "{off}");
    }
}
