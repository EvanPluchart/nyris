//! Coloration syntaxique du diff : le surligneur du kit (tree-sitter), derrière un cache par texte de
//! bloc. `set_files` du kit jette toutes les présentations à chaque lot du combiné ; sans cache,
//! chaque lot recolorerait tous les fichiers déjà chargés. Avec lui, seul un bloc jamais vu passe
//! par tree-sitter.

use std::collections::HashMap;
use std::hash::{BuildHasher as _, RandomState};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gpui::HighlightStyle;
use gpui_kit::component::Rope;
use gpui_kit::component::highlighter::{HighlightTheme, SyntaxHighlighter};

type Spans = Vec<(Range<usize>, HighlightStyle)>;

/// Blocs gardés au plus.
// ponytail: tout est vidé au-delà ; une éviction LRU si un combiné dépasse souvent ce plafond.
const CAPACITY: usize = 4096;

/// Clé d'un bloc : thème, langue, longueur et empreinte du texte. Une collision d'empreinte ne coûte
/// que des couleurs.
type Key = (String, String, usize, u64);

/// Cache d'un onglet ; `misses` : blocs passés par tree-sitter (tests).
#[derive(Default)]
pub(crate) struct SyntaxCache {
    spans: Mutex<HashMap<Key, Arc<Spans>>>,
    hasher: RandomState,
    pub(crate) misses: AtomicUsize,
}

/// Le surligneur à poser sur le `DiffState` : styles résolus sur `theme` (à reposer quand il change).
pub(crate) fn highlighter(
    cache: Arc<SyntaxCache>,
    theme: Arc<HighlightTheme>,
) -> impl Fn(&str, &str) -> Spans + Send + Sync + 'static {
    move |language, text| {
        let key = (
            theme.name.clone(),
            language.to_owned(),
            text.len(),
            cache.hasher.hash_one(text),
        );
        if let Some(spans) = cache.spans.lock().unwrap().get(&key) {
            return spans.to_vec();
        }
        cache.misses.fetch_add(1, Ordering::Relaxed);
        let mut highlighter = SyntaxHighlighter::new(language);
        highlighter.update(None, &Rope::from_str(text), None);
        let spans: Spans = highlighter
            .styles(&(0..text.len()), &*theme)
            .into_iter()
            .filter(|(_, style)| *style != HighlightStyle::default())
            .collect();
        let mut map = cache.spans.lock().unwrap();
        if map.len() >= CAPACITY {
            map.clear();
        }
        map.insert(key, Arc::new(spans.clone()));
        spans
    }
}
