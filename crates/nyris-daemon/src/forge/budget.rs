//! Budget d'API par hôte, disjoncteur et cache d'ETag (pur : l'horloge est passée, en ms depuis l'époque).
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : planchers et niveaux (`rate-limit.ts`),
//! disjoncteur 70 s pour `search`, 5 min sinon (`gh-rate-limit-breaker.ts`), réessais
//! (`gh-retry-policy.ts`, appliqués par `exec.rs`).

use std::collections::VecDeque;

use nyris_protocol::v1;
use serde_json::Value;

use crate::projects::err;

/// Seau de quota de GitHub (`rate_limit.resources`) ; GitLab n'en a qu'un, compté en `Core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bucket {
    Core,
    Graphql,
    Search,
}

impl Bucket {
    const ALL: [Bucket; 3] = [Bucket::Core, Bucket::Graphql, Bucket::Search];

    fn name(self) -> &'static str {
        match self {
            Bucket::Core => "core",
            Bucket::Graphql => "graphql",
            Bucket::Search => "search",
        }
    }

    /// Requêtes gardées pour les gestes : un appel de fond n'y touche pas.
    fn floor(self) -> u64 {
        match self {
            Bucket::Core | Bucket::Graphql => 50,
            Bucket::Search => 2,
        }
    }

    /// Durée du disjoncteur ouvert.
    fn breaker_ms(self) -> i64 {
        match self {
            Bucket::Search => 70_000,
            Bucket::Core | Bucket::Graphql => 300_000,
        }
    }
}

/// Fenêtre de quota connue d'un seau.
#[derive(Debug, Clone, Copy)]
struct Window {
    limit: u64,
    remaining: u64,
    reset_ms: i64,
}

/// Premier recul hors ligne, puis doublé (4 fois au plus) jusqu'à `OFFLINE_MAX` (Orca).
const OFFLINE_FIRST: i64 = 60_000;
const OFFLINE_MAX: i64 = 15 * 60_000;

/// Budget d'un hôte.
#[derive(Debug, Default)]
pub(crate) struct Budget {
    windows: [Option<Window>; 3],
    /// Disjoncteur ouvert jusqu'à (ms), par seau.
    tripped: [i64; 3],
    /// Hors ligne depuis une erreur réseau : (prochain appel d'arrière-plan permis, recul), jusqu'au premier
    /// succès.
    offline: Option<(i64, i64)>,
}

impl Budget {
    /// `gh api rate_limit` : `resources.<seau>.{limit, remaining, reset}` (`reset` en secondes) ; une
    /// fenêtre déjà échue ou mal formée est ignorée.
    #[allow(
        dead_code,
        reason = "`gh api rate_limit` : la cadence lit les en-têtes `x-ratelimit-*` des réponses"
    )]
    pub(crate) fn update_github(&mut self, json: &Value, now: i64) {
        for bucket in Bucket::ALL {
            let w = &json["resources"][bucket.name()];
            let reset = w["reset"].as_i64().and_then(|s| s.checked_mul(1000));
            if let (Some(limit), Some(remaining), Some(reset_ms)) =
                (w["limit"].as_u64(), w["remaining"].as_u64(), reset)
            {
                self.set(bucket, limit, remaining, reset_ms, now);
            }
        }
    }

    fn set(&mut self, bucket: Bucket, limit: u64, remaining: u64, reset_ms: i64, now: i64) {
        if reset_ms > now && remaining <= limit {
            self.windows[bucket as usize] = Some(Window {
                limit,
                remaining,
                reset_ms,
            });
        }
    }

    /// En-têtes de `glab api -i` : `ratelimit-remaining`, `ratelimit-limit`, `ratelimit-reset` (secondes).
    pub(crate) fn update_gitlab(&mut self, headers: &[(String, String)], now: i64) {
        let get = |name: &str| {
            let (_, v) = headers.iter().find(|(k, _)| k == name)?;
            v.trim().parse::<u64>().ok()
        };
        let reset = get("ratelimit-reset").and_then(|s| i64::try_from(s).ok()?.checked_mul(1000));
        if let (Some(limit), Some(remaining), Some(reset_ms)) =
            (get("ratelimit-limit"), get("ratelimit-remaining"), reset)
        {
            self.set(Bucket::Core, limit, remaining, reset_ms, now);
        }
    }

    /// En-têtes `x-ratelimit-*` d'une réponse `--include` de GitHub (`x-ratelimit-resource` : le seau).
    pub(crate) fn update_github_headers(&mut self, headers: &[(String, String)], now: i64) {
        let get = |name: &str| Some(headers.iter().find(|(k, _)| k == name)?.1.trim());
        let num = |name: &str| get(name)?.parse::<u64>().ok();
        let bucket = Bucket::ALL
            .into_iter()
            .find(|b| get("x-ratelimit-resource") == Some(b.name()));
        let reset = num("x-ratelimit-reset").and_then(|s| i64::try_from(s).ok()?.checked_mul(1000));
        if let (Some(bucket), Some(limit), Some(remaining), Some(reset_ms)) = (
            bucket,
            num("x-ratelimit-limit"),
            num("x-ratelimit-remaining"),
            reset,
        ) {
            self.set(bucket, limit, remaining, reset_ms, now);
        }
    }

    /// Erreur réseau à `now` : hors ligne, recul de 60 s doublé jusqu'à 15 min.
    pub(crate) fn went_offline(&mut self, now: i64) {
        let backoff = self
            .offline
            .map_or(OFFLINE_FIRST, |(_, b)| (b * 2).min(OFFLINE_MAX));
        self.offline = Some((now.saturating_add(backoff), backoff));
    }

    /// Un appel a réussi : de nouveau en ligne.
    pub(crate) fn online(&mut self) {
        self.offline = None;
    }

    /// Hors ligne (jusqu'au premier succès).
    pub(crate) fn is_offline(&self) -> bool {
        self.offline.is_some()
    }

    /// Une requête partie : le reste connu baisse d'un.
    pub(crate) fn debit(&mut self, bucket: Bucket) {
        if let Some(w) = &mut self.windows[bucket as usize] {
            w.remaining = w.remaining.saturating_sub(1);
        }
    }

    /// `forge_rate_limited` si le disjoncteur du seau est ouvert, ou si un appel de fond passerait sous le
    /// plancher d'une fenêtre en cours ; `forge_offline` pour un appel de fond pendant le recul hors ligne.
    /// Un geste passe le plancher et le recul, jamais le disjoncteur.
    pub(crate) fn allow(&self, bucket: Bucket, gesture: bool, now: i64) -> Result<(), v1::Error> {
        let name = bucket.name();
        if let Some((retry_at, _)) = self.offline
            && now < retry_at
            && !gesture
        {
            let secs = (retry_at - now + 999) / 1000;
            return Err(err("forge_offline", format!("offline: retry in {secs} s")));
        }
        let until = self.tripped[bucket as usize];
        if now < until {
            let secs = (until - now + 999) / 1000;
            return Err(err(
                "forge_rate_limited",
                format!("{name} rate limit: retry in {secs} s"),
            ));
        }
        let low = self.windows[bucket as usize]
            .is_some_and(|w| w.reset_ms > now && w.remaining < bucket.floor());
        if low && !gesture {
            return Err(err(
                "forge_rate_limited",
                format!("{name} budget kept for user actions"),
            ));
        }
        Ok(())
    }

    /// Ouvre le disjoncteur du seau.
    pub(crate) fn trip(&mut self, bucket: Bucket, now: i64) {
        self.tripped[bucket as usize] = now.saturating_add(bucket.breaker_ms());
    }

    /// Disjoncteur d'un seau ouvert à `now`.
    pub(crate) fn breaker_open(&self, now: i64) -> bool {
        self.tripped.iter().any(|&until| now < until)
    }

    /// Chiffres du budget pour `ForgeHost` : restes et limite connus (0 : inconnu), prochaine remise
    /// (`core`), fin du disjoncteur le plus lointain (0 : fermé).
    pub(crate) fn fill(&self, host: &mut v1::ForgeHost, now: i64) {
        let w = |b: Bucket| self.windows[b as usize].filter(|w| w.reset_ms > now);
        let remaining =
            |b: Bucket| w(b).map_or(0, |w| u32::try_from(w.remaining).unwrap_or(u32::MAX));
        host.core_remaining = remaining(Bucket::Core);
        host.core_limit = w(Bucket::Core).map_or(0, |w| u32::try_from(w.limit).unwrap_or(u32::MAX));
        host.graphql_remaining = remaining(Bucket::Graphql);
        host.search_remaining = remaining(Bucket::Search);
        host.reset_at = w(Bucket::Core).map_or(0, |w| w.reset_ms);
        host.breaker_until = self
            .tripped
            .iter()
            .copied()
            .filter(|&t| now < t)
            .max()
            .unwrap_or(0);
    }

    /// `ok`, `low` (moins de 25 % restants) ou `critical` (moins de 10 %), d'après le seau le plus bas de
    /// `core` et `graphql` (`search`, 30 par minute, ne dit rien du reste).
    pub(crate) fn level(&self) -> &'static str {
        let percent = [Bucket::Core, Bucket::Graphql]
            .iter()
            .filter_map(|b| self.windows[*b as usize])
            .filter(|w| w.limit > 0)
            .map(|w| w.remaining * 100 / w.limit)
            .min();
        match percent {
            Some(p) if p < 10 => "critical",
            Some(p) if p < 25 => "low",
            _ => "ok",
        }
    }
}

/// Entrées gardées par `Etags`.
const ETAGS_MAX: usize = 512;
/// Octets gardés par `Etags`, tous corps confondus.
const ETAGS_BYTES: usize = 32 * 1024 * 1024;
/// Corps plus gros : jamais gardé.
const ETAG_BODY_MAX: usize = 1024 * 1024;

/// Cache LRU des réponses à ETag : clé = hôte + chemin, valeur = ETag + corps. Borné en entrées et en octets
/// (la sortie de l'hébergeur n'est pas fiable).
// ponytail: recherche linéaire sur 512 entrées au plus ; un index si le cache grossit.
#[derive(Debug, Default)]
pub(crate) struct Etags {
    entries: VecDeque<(String, String, Vec<u8>)>,
    bytes: usize,
}

impl Etags {
    /// ETag et corps gardés pour `host` + `path`, remontés en tête.
    pub(crate) fn get(&mut self, host: &str, path: &str) -> Option<(&str, &[u8])> {
        let key = etag_key(host, path);
        let at = self.entries.iter().position(|(k, _, _)| *k == key)?;
        let entry = self.entries.remove(at)?;
        self.entries.push_front(entry);
        let (_, etag, body) = self.entries.front()?;
        Some((etag, body))
    }

    /// Garde `etag` et `body` pour `host` + `path` (remplace l'ancien) ; un corps de plus de 1 Mio n'est
    /// jamais gardé, et l'ancien part quand même.
    pub(crate) fn put(&mut self, host: &str, path: &str, etag: &str, body: Vec<u8>) {
        let key = etag_key(host, path);
        if let Some(at) = self.entries.iter().position(|(k, _, _)| *k == key)
            && let Some(old) = self.entries.remove(at)
        {
            self.bytes -= entry_bytes(&old);
        }
        if body.len() > ETAG_BODY_MAX || etag.len() > 1024 {
            return;
        }
        let entry = (key, etag.to_owned(), body);
        self.bytes += entry_bytes(&entry);
        self.entries.push_front(entry);
        while self.entries.len() > ETAGS_MAX || self.bytes > ETAGS_BYTES {
            let Some(old) = self.entries.pop_back() else {
                break;
            };
            self.bytes -= entry_bytes(&old);
        }
    }
}

fn etag_key(host: &str, path: &str) -> String {
    format!("{host}\n{path}")
}

fn entry_bytes((key, etag, body): &(String, String, Vec<u8>)) -> usize {
    key.len() + etag.len() + body.len()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: i64 = 1_000_000_000_000;

    fn github(core: (u64, u64), graphql: (u64, u64), search: (u64, u64)) -> Value {
        let reset = NOW / 1000 + 600;
        let w = |(limit, remaining): (u64, u64)| json!({ "limit": limit, "remaining": remaining, "reset": reset, "used": limit - remaining });
        json!({ "resources": { "core": w(core), "graphql": w(graphql), "search": w(search) } })
    }

    fn code(r: Result<(), v1::Error>) -> String {
        r.err().map(|e| e.code).unwrap_or_default()
    }

    /// Sous le plancher (50 / 50 / 2), un appel de fond est refusé, un geste passe ; fenêtre échue ou
    /// inconnue : tout passe.
    #[test]
    fn floors_block_background_not_gestures() {
        let mut b = Budget::default();
        assert!(b.allow(Bucket::Core, false, NOW).is_ok(), "inconnu");
        b.update_github(&github((5000, 50), (5000, 49), (30, 2)), NOW);
        assert!(b.allow(Bucket::Core, false, NOW).is_ok());
        assert_eq!(
            code(b.allow(Bucket::Graphql, false, NOW)),
            "forge_rate_limited"
        );
        assert!(b.allow(Bucket::Graphql, true, NOW).is_ok(), "geste");
        assert!(b.allow(Bucket::Search, false, NOW).is_ok());
        b.debit(Bucket::Search);
        assert_eq!(
            code(b.allow(Bucket::Search, false, NOW)),
            "forge_rate_limited"
        );
        b.debit(Bucket::Core);
        assert_eq!(
            code(b.allow(Bucket::Core, false, NOW)),
            "forge_rate_limited"
        );
        // Fenêtre échue : le quota est revenu.
        assert!(b.allow(Bucket::Core, false, NOW + 601_000).is_ok());
        // GitLab : un seul seau, `Core`.
        let mut g = Budget::default();
        let h = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        let reset = (NOW / 1000 + 60).to_string();
        g.update_gitlab(
            &[
                h("ratelimit-limit", "2000"),
                h("ratelimit-remaining", "10"),
                h("ratelimit-reset", &reset),
            ],
            NOW,
        );
        assert_eq!(
            code(g.allow(Bucket::Core, false, NOW)),
            "forge_rate_limited"
        );
        assert!(g.allow(Bucket::Core, true, NOW).is_ok());
        // Données hostiles ou mal formées : ignorées, sans panique.
        let mut x = Budget::default();
        x.update_github(
            &json!({ "resources": { "core": { "limit": "5000" } } }),
            NOW,
        );
        x.update_github(&json!([1, 2]), NOW);
        x.update_gitlab(&[h("ratelimit-remaining", "-1")], NOW);
        assert!(x.allow(Bucket::Core, false, NOW).is_ok());
    }

    /// Disjoncteur : 70 s pour `search`, 5 min pour les autres ; il bloque aussi les gestes, seau par seau.
    #[test]
    fn breaker_durations() {
        let mut b = Budget::default();
        b.trip(Bucket::Search, NOW);
        b.trip(Bucket::Core, NOW);
        for gesture in [false, true] {
            assert_eq!(
                code(b.allow(Bucket::Search, gesture, NOW + 69_999)),
                "forge_rate_limited"
            );
            assert_eq!(
                code(b.allow(Bucket::Core, gesture, NOW + 299_999)),
                "forge_rate_limited"
            );
        }
        assert!(b.allow(Bucket::Graphql, false, NOW).is_ok());
        assert!(b.allow(Bucket::Search, false, NOW + 70_000).is_ok());
        assert!(b.allow(Bucket::Core, false, NOW + 300_000).is_ok());
    }

    /// Chiffres de `ForgeHost` : restes connus, remise de `core`, disjoncteur ouvert le plus lointain.
    #[test]
    fn fills_forge_host() {
        let mut b = Budget::default();
        let mut h = v1::ForgeHost::default();
        b.fill(&mut h, NOW);
        assert_eq!(
            (h.core_limit, h.reset_at, h.breaker_until),
            (0, 0, 0),
            "inconnu"
        );
        b.update_github(&github((5000, 1250), (5000, 4000), (30, 7)), NOW);
        b.trip(Bucket::Search, NOW);
        assert!(b.breaker_open(NOW + 69_999) && !b.breaker_open(NOW + 70_000));
        b.fill(&mut h, NOW);
        assert_eq!(
            (
                h.core_remaining,
                h.core_limit,
                h.graphql_remaining,
                h.search_remaining
            ),
            (1250, 5000, 4000, 7)
        );
        assert!(h.reset_at > NOW);
        assert_eq!(h.breaker_until, NOW + 70_000);
    }

    #[test]
    fn levels() {
        let mut b = Budget::default();
        assert_eq!(b.level(), "ok", "inconnu");
        b.update_github(&github((5000, 1250), (5000, 5000), (30, 0)), NOW);
        assert_eq!(b.level(), "ok", "25 % tout juste ; search ignoré");
        b.debit(Bucket::Core);
        assert_eq!(b.level(), "low");
        b.update_github(&github((5000, 5000), (5000, 499), (30, 30)), NOW);
        assert_eq!(b.level(), "critical");
    }

    /// Hors ligne : recul 60 s, doublé jusqu'à 15 min (4 doublements) ; un appel de fond attend, un geste
    /// passe ; le premier succès remet en ligne.
    #[test]
    fn offline_backoff() {
        let mut b = Budget::default();
        assert!(!b.is_offline());
        let mut at = NOW;
        for want in [60, 120, 240, 480, 900, 900] {
            b.went_offline(at);
            assert!(b.is_offline());
            let until = at + want * 1000;
            assert_eq!(
                code(b.allow(Bucket::Core, false, until - 1)),
                "forge_offline",
                "{want} s"
            );
            assert!(b.allow(Bucket::Core, true, until - 1).is_ok(), "geste");
            assert!(b.allow(Bucket::Core, false, until).is_ok(), "{want} s");
            at = until;
        }
        b.online();
        assert!(!b.is_offline());
        b.went_offline(at);
        assert_eq!(
            code(b.allow(Bucket::Core, false, at + 59_999)),
            "forge_offline",
            "recul remis à 60 s"
        );
    }

    /// En-têtes de GitHub : `x-ratelimit-resource` choisit le seau ; sans lui, rien.
    #[test]
    fn github_headers_fill_bucket() {
        let h = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        let reset = (NOW / 1000 + 600).to_string();
        let mut b = Budget::default();
        let mut headers = vec![
            h("x-ratelimit-limit", "5000"),
            h("x-ratelimit-remaining", "40"),
            h("x-ratelimit-reset", &reset),
        ];
        b.update_github_headers(&headers, NOW);
        assert!(b.allow(Bucket::Core, false, NOW).is_ok(), "seau inconnu");
        headers.push(h("x-ratelimit-resource", "graphql"));
        b.update_github_headers(&headers, NOW);
        assert_eq!(
            code(b.allow(Bucket::Graphql, false, NOW)),
            "forge_rate_limited"
        );
        assert!(b.allow(Bucket::Core, false, NOW).is_ok());
    }

    /// 512 entrées au plus, la moins récemment lue part la première ; clé = hôte + chemin.
    #[test]
    fn etag_lru_512() {
        let mut e = Etags::default();
        for i in 0..512 {
            e.put("h", &format!("/p/{i}"), &format!("\"e{i}\""), vec![b'x']);
        }
        assert!(e.get("h", "/p/0").is_some(), "lu : remonte en tête");
        e.put("h", "/p/512", "\"e512\"", vec![b'y']);
        assert!(e.get("h", "/p/1").is_none(), "le plus ancien est parti");
        assert!(e.get("h", "/p/0").is_some());
        assert_eq!(e.get("h", "/p/512"), Some(("\"e512\"", &b"y"[..])));
        assert!(e.get("autre", "/p/512").is_none(), "hôte dans la clé");
        e.put("h", "/p/512", "\"neuf\"", vec![b'z']);
        assert_eq!(e.get("h", "/p/512"), Some(("\"neuf\"", &b"z"[..])));
        assert_eq!(e.entries.len(), 512);
    }

    /// Borne en octets : 32 Mio au total ; un corps de plus de 1 Mio n'est jamais gardé (l'ancien part).
    #[test]
    fn etag_lru_byte_cap() {
        let mut e = Etags::default();
        e.put("h", "/gros", "\"a\"", vec![0; 10]);
        e.put("h", "/gros", "\"b\"", vec![0; ETAG_BODY_MAX + 1]);
        assert!(e.get("h", "/gros").is_none());
        for i in 0..40 {
            e.put("h", &format!("/{i}"), "\"e\"", vec![0; ETAG_BODY_MAX]);
        }
        assert!(e.bytes <= ETAGS_BYTES, "{}", e.bytes);
        assert!(e.get("h", "/0").is_none(), "les plus anciens partent");
        assert!(e.get("h", "/39").is_some());
    }
}
