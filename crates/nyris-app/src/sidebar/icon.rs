//! Icônes et couleurs des projets (spec §5.11) : marque de chaque projet (emoji, lettres, icône du
//! jeu Nyris, image), deux lettres uniques sans icône, image choisie ou détectée dans le dossier
//! (localement, aucun accès réseau), et le dialogue « Icône et couleur ».
//!
//! D'après Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») : monogramme de
//! `src/shared/repository/appearance/repo-monogram.ts` (`suggestRepoMonogram`) ; formes d'`icon_json`
//! et plafond de 256 Kio de `src/shared/repository/appearance/repo-icon.ts` ; noms du jeu d'icônes de
//! `src/renderer/src/components/repo/repo-icon.tsx` ; détection de
//! `src/main/repository-icons/repo-icon-file-detection.ts`,
//! `src/main/repository-icons/repo-icon-source-href.ts` et
//! `src/main/repository-icons/repo-icon-href-candidates.ts`. Valeurs et règles seulement, code écrit
//! pour Nyris.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui::{
    App, AppContext as _, Context, Entity, ImageFormat, IntoElement, PathPromptOptions, Render,
    Subscription, Window, div, prelude::*, px,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use serde_json::{Value, json};

use super::card::{self, BADGES, Mark};
use super::form::{self, Form, FormView};
use super::hex;

/// Jeu d'icônes Nyris : nom gardé dans `icon_json` (celui d'Orca, pour les projets importés) et
/// icône Lucide servie par `NyrisAssets`. `Code2` d'Orca s'appelle `CodeXml` dans Lucide aujourd'hui.
pub(crate) const ICONS: [(&str, IconName); 16] = [
    ("Folder", IconName::Folder),
    ("Code2", IconName::CodeXml),
    ("SquareTerminal", IconName::SquareTerminal),
    ("Bot", IconName::Bot),
    ("Package", IconName::Package),
    ("Database", IconName::Database),
    ("Globe", IconName::Globe),
    ("Server", IconName::Server),
    ("Cpu", IconName::Cpu),
    ("Layers", IconName::Layers),
    ("Braces", IconName::Braces),
    ("Rocket", IconName::Rocket),
    ("Wrench", IconName::Wrench),
    ("Briefcase", IconName::Briefcase),
    ("Palette", IconName::Palette),
    ("Sparkles", IconName::Sparkles),
];

/// Nom lu par le lecteur d'écran, dans l'ordre d'`ICONS`.
const ICON_LABELS: [&str; 16] = [
    "Dossier",
    "Code",
    "Terminal",
    "Robot",
    "Paquet",
    "Base de données",
    "Globe",
    "Serveur",
    "Processeur",
    "Couches",
    "Accolades",
    "Fusée",
    "Clé",
    "Mallette",
    "Palette",
    "Étincelles",
];

/// Nom des 8 couleurs, dans l'ordre de `BADGES`.
const COLOR_NAMES: [&str; 8] = [
    "Gris",
    "Rouge",
    "Orange",
    "Jaune",
    "Vert",
    "Turquoise",
    "Violet",
    "Rose",
];

/// Mots qui ne disent pas quel projet c'est : ils ne donnent pas de lettre.
const FILLER: [&str; 18] = [
    "the", "a", "an", "of", "and", "js", "ts", "jsx", "tsx", "py", "rb", "rs", "io", "com", "org",
    "net", "dev", "git",
];

/// Accent combinant (nom NFD de macOS) : reste dans son mot sans y être une lettre.
fn combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// Mots du nom : coupés aux séparateurs, minuscule ou chiffre suivi d'une capitale, et passage
/// lettre / chiffre ; sans les mots vides, sauf s'il ne reste qu'eux.
fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let (mut cur, mut prev) = (String::new(), None::<char>);
    for c in name.chars() {
        if combining(c) {
            continue;
        }
        if !c.is_alphanumeric() {
            words.extend((!cur.is_empty()).then(|| std::mem::take(&mut cur)));
            prev = None;
            continue;
        }
        let split = prev.is_some_and(|p| {
            ((p.is_lowercase() || p.is_numeric()) && c.is_uppercase())
                || (p.is_alphabetic() && c.is_numeric())
                || (p.is_numeric() && c.is_alphabetic())
        });
        if split {
            words.push(std::mem::take(&mut cur));
        }
        cur.push(c);
        prev = Some(c);
    }
    words.extend((!cur.is_empty()).then_some(cur));
    let meaningful: Vec<String> = words
        .iter()
        .filter(|w| !FILLER.contains(&w.to_lowercase().as_str()))
        .cloned()
        .collect();
    if meaningful.is_empty() {
        words
    } else {
        meaningful
    }
}

fn latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}' | '\u{2c60}'..='\u{2c7f}'
            | '\u{a720}'..='\u{a7ff}' | '\u{ab30}'..='\u{ab6f}')
}

/// Lettre d'une écriture non latine, ou caractère pleine chasse : seule sur la marque.
fn single_glyph(c: char) -> bool {
    matches!(c, '\u{ff01}'..='\u{ff60}') || (c.is_alphabetic() && !latin(c))
}

/// Une ou deux lettres pour `name` (Orca `suggestRepoMonogram`), la première libre parmi les
/// candidates : initiale + initiale de chaque mot suivant, deux premières lettres, initiale + chaque
/// consonne, initiale + chaque lettre, deux premières lettres des mots suivants, initiale seule.
/// Toutes prises : la première. Écriture non latine : la première lettre seule, prise ou non.
// ponytail: caractère par caractère, ni NFC ni graphèmes ; `unicode-segmentation` si une écriture
// à signes combinants (dévanagari, thaï) s'affiche coupée.
pub(crate) fn monogram(name: &str, taken: &HashSet<String>) -> String {
    let words: Vec<Vec<char>> = words(name)
        .iter()
        .map(|w| {
            w.to_uppercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect()
        })
        .filter(|w: &Vec<char>| !w.is_empty())
        .collect();
    let Some((first, rest)) = words.split_first() else {
        return "?".into();
    };
    let lead = first[0];
    if single_glyph(lead) {
        return lead.into();
    }
    let later = &first[1..];
    let pair = |a: char, b: Option<char>| -> String { std::iter::once(a).chain(b).collect() };
    let consonant = |c: &&char| c.is_alphabetic() && !"AEIOUY".contains(**c);
    let candidates: Vec<String> = rest
        .iter()
        .map(|w| pair(lead, Some(w[0])))
        .chain([pair(lead, later.first().copied())])
        .chain(later.iter().filter(consonant).map(|c| pair(lead, Some(*c))))
        .chain(later.iter().map(|c| pair(lead, Some(*c))))
        .chain(rest.iter().map(|w| pair(w[0], w.get(1).copied())))
        .chain([lead.into()])
        .filter(|c: &String| c.chars().count() == 1 || !c.chars().any(single_glyph))
        .collect();
    let used: HashSet<String> = taken.iter().map(|t| t.to_uppercase()).collect();
    candidates
        .iter()
        .find(|c| !used.contains(*c))
        .or(candidates.first())
        .cloned()
        .unwrap_or_else(|| "?".into())
}

/// Clé du cache des images d'icône (`id`, `icon_json`) d'un projet à image `data:`.
pub(crate) fn image_key(p: &v1::Project) -> Option<(String, String)> {
    let icon: Value = serde_json::from_str(&p.icon_json).ok()?;
    let data = icon["type"] == "image" && icon["src"].as_str()?.starts_with("data:");
    data.then(|| (p.id.clone(), p.icon_json.clone()))
}

/// Images normalisées, par `image_key` ; `None` : image refusée (lettres).
pub(crate) type Images = HashMap<(String, String), Option<Arc<gpui::Image>>>;

/// Image d'une icône gardée ou importée (`data:` PNG ou WebP), normalisée comme à l'envoi : GPUI ne
/// décode jamais que notre PNG. Autre chose (`https:`, base64 invalide, image refusée) : rien.
/// Coûteux (décodage) : hors du fil de l'interface, une fois par `image_key`.
pub(crate) fn stored_image(icon_json: &str) -> Option<Arc<gpui::Image>> {
    let icon: Value = serde_json::from_str(icon_json).ok()?;
    let data = match icon["src"].as_str()?.split_once(";base64,")? {
        ("data:image/png" | "data:image/webp", data) => data,
        _ => return None,
    };
    let data: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    let png = normalize(&STANDARD.decode(data).ok()?).ok()?;
    Some(Arc::new(gpui::Image::from_bytes(ImageFormat::Png, png)))
}

/// Marque choisie dans l'icône du projet : emoji ou lettres (`card::mark`), icône du jeu, image
/// `data:` déjà normalisée dans `images` ; sinon rien.
fn chosen(p: &v1::Project, images: &Images) -> Option<Mark> {
    card::mark(p).or_else(|| {
        let icon: Value = serde_json::from_str(&p.icon_json).ok()?;
        match icon["type"].as_str()? {
            "lucide" => {
                let name = icon["name"].as_str()?;
                let (_, glyph) = ICONS.iter().find(|(n, _)| *n == name)?;
                Some(Mark::Icon(*glyph))
            }
            "image" => {
                let key = (p.id.clone(), p.icon_json.clone());
                images.get(&key).cloned().flatten().map(Mark::Image)
            }
            _ => None,
        }
    })
}

/// Marque de chaque projet. Les lettres choisies sont réservées d'abord ; puis, du plus ancien au
/// plus récent (`created_at`, puis `id`), un projet sans marque reçoit un monogramme libre : un
/// projet ajouté ne change pas les lettres d'un ancien. Une image pas encore dans `images` garde sa
/// marque de `previous` (lettres réservées), sinon n'en a aucune et ne prend pas de lettres : rien
/// ne bouge quand elle arrive ou est refusée.
pub(crate) fn marks(
    snap: &v1::ProjectSnapshot,
    images: &Images,
    previous: &HashMap<String, Mark>,
) -> HashMap<String, Mark> {
    let mut projects: Vec<&v1::Project> = snap.projects.iter().collect();
    projects.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    let pending = |p: &v1::Project| image_key(p).is_some_and(|k| !images.contains_key(&k));
    let chosen: Vec<(&v1::Project, Option<Mark>)> = projects
        .into_iter()
        .filter_map(|p| match chosen(p, images) {
            None if pending(p) => previous.get(&p.id).map(|m| (p, Some(m.clone()))),
            m => Some((p, m)),
        })
        .collect();
    let mut taken: HashSet<String> = chosen
        .iter()
        .filter_map(|(_, m)| match m {
            Some(Mark::Letters(l)) => Some(l.to_uppercase()),
            _ => None,
        })
        .collect();
    chosen
        .into_iter()
        .map(|(p, m)| {
            let m = m.unwrap_or_else(|| {
                let letters = monogram(&p.name, &taken);
                taken.insert(letters.clone());
                Mark::Letters(letters)
            });
            (p.id.clone(), m)
        })
        .collect()
}

/// Orca `MAX_REPO_ICON_UPLOAD_BYTES`.
const MAX_IMAGE: usize = 256 * 1024;
const TOO_BIG: &str = "Image trop lourde (256 Kio au plus)";
const BAD_FORMAT: &str = "Format non pris en charge (PNG ou WebP)";
const UNREADABLE: &str = "Image illisible";
const NOT_FILE: &str = "Pas un fichier ordinaire";
/// Plus grand côté accepté. La marque fait 16 px, et GPUI décode l'image entière : un petit fichier
/// qui annonce des dimensions énormes, ou beaucoup d'images animées, serait une bombe de
/// décompression.
const MAX_SIDE: u32 = 1024;
const TOO_WIDE: &str = "Image trop grande (1024 px de côté au plus)";
const ANIMATED: &str = "Image animée non prise en charge";
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Chaque bloc d'image (`VP8 `, `VP8L`) annonce la taille `canvas`. `image-webp` 0.2.5 alloue une
/// image `VP8 ` d'après son propre en-tête avant de le comparer au canevas d'un `VP8X`
/// (`decoder.rs`, `InconsistentImageSizes`) : 1 × 1 annoncé, 16383² alloués sinon. En-tête lu dans
/// la longueur annoncée du bloc ; illisible, ou bloc plus long que le fichier : refusé. Un bloc
/// `ANIM` ou `ANMF`, même sans le drapeau d'animation : animée.
fn frames_fit(b: &[u8], canvas: (u32, u32)) -> Result<(), &'static str> {
    let u14 = |d: &[u8]| u32::from(u16::from_le_bytes([d[0], d[1]]) & 0x3fff);
    let mut at = 12usize;
    while let (Some(kind), Some(len)) = (b.get(at..at + 4), b.get(at + 4..at + 8)) {
        let len = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
        // Bloc plus long que le fichier : refusé.
        let data = b.get(at + 8..at + 8 + len).ok_or(UNREADABLE)?;
        let size = match kind {
            b"ANIM" | b"ANMF" => return Err(ANIMATED),
            b"VP8 " => data
                .get(..10)
                .filter(|d| d[3..6] == [0x9d, 0x01, 0x2a])
                .map(|d| (u14(&d[6..]), u14(&d[8..]))),
            b"VP8L" => data.get(..5).filter(|d| d[0] == 0x2f).map(|d| {
                let v = u32::from_le_bytes([d[1], d[2], d[3], d[4]]);
                ((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1)
            }),
            _ => Some(canvas),
        };
        if size != Some(canvas) {
            return Err(UNREADABLE);
        }
        at = at
            .saturating_add(8)
            .saturating_add(len)
            .saturating_add(len & 1);
    }
    Ok(())
}

/// Plus grand côté d'une icône normalisée : la marque fait 16 px (32 en Retina, 4× de marge).
const NORMALIZED: u32 = 128;

/// L'image `bytes` (PNG ou WebP, fixe, 1024 px de côté au plus) décodée sous `Limits` par la crate
/// `image`, réduite à 128 px de côté au plus, réécrite en PNG RGBA8 sans métadonnée (ni `iCCP`, ni
/// texte, ni EXIF). GPUI ne décode jamais que ce PNG : aucun écart possible entre notre contrôle et
/// son décodage (profil `iCCP` gonflé, bloc d'image qui contredit le canevas…).
pub(crate) fn normalize(bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    use image::codecs::png::{PngDecoder, PngEncoder};
    use image::codecs::webp::WebPDecoder;
    use image::error::LimitErrorKind;
    use image::{DynamicImage, ImageDecoder as _, ImageEncoder as _};
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    // Borne aussi le profil `iCCP` que `png` gonfle (et jette en silence au-delà).
    limits.max_alloc = Some(8 * 1024 * 1024);
    let refused = |e: image::ImageError| match e {
        image::ImageError::Limits(l) if matches!(l.kind(), LimitErrorKind::DimensionError) => {
            TOO_WIDE
        }
        _ => UNREADABLE,
    };
    let fixed = |(w, h): (u32, u32), animated: bool| match (w, h) {
        _ if animated => Err(ANIMATED),
        (0, _) | (_, 0) => Err(UNREADABLE),
        _ if w > MAX_SIDE || h > MAX_SIDE => Err(TOO_WIDE),
        _ => Ok(()),
    };
    let image = if bytes.starts_with(&PNG_MAGIC) {
        let png = PngDecoder::with_limits(Cursor::new(bytes), limits).map_err(refused)?;
        fixed(png.dimensions(), png.is_apng().map_err(refused)?)?;
        DynamicImage::from_decoder(png).map_err(refused)?
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        let mut webp = WebPDecoder::new(Cursor::new(bytes)).map_err(refused)?;
        webp.set_limits(limits).map_err(refused)?;
        frames_fit(bytes, webp.dimensions())?;
        fixed(webp.dimensions(), webp.has_animation())?;
        DynamicImage::from_decoder(webp).map_err(refused)?
    } else {
        return Err(BAD_FORMAT);
    };
    let image = if image.width() > NORMALIZED || image.height() > NORMALIZED {
        image.thumbnail(NORMALIZED, NORMALIZED)
    } else {
        image
    };
    let rgba = image.into_rgba8();
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &rgba,
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| UNREADABLE)?;
    Ok(png)
}

/// `icon_json` d'une image venue de `source` (`upload`, `file`) : 256 Kio au plus, gardée telle que
/// `normalize` la rend (PNG).
fn encode(bytes: &[u8], source: &str) -> Result<String, &'static str> {
    if bytes.len() > MAX_IMAGE {
        return Err(TOO_BIG);
    }
    let src = format!(
        "data:image/png;base64,{}",
        STANDARD.encode(normalize(bytes)?)
    );
    Ok(json!({"type": "image", "src": src, "source": source}).to_string())
}

/// Image choisie par l'utilisateur.
pub(crate) fn image_icon(bytes: &[u8]) -> Result<String, &'static str> {
    encode(bytes, "upload")
}

/// Le fichier `path`, taille vérifiée avant de lire, lecture bornée à `MAX_IMAGE + 1` octets
/// (le fichier peut grossir entre-temps).
fn read_capped(path: &Path) -> Result<Vec<u8>, &'static str> {
    // Avant d'ouvrir : une FIFO bloquerait `open`.
    if !std::fs::metadata(path).map_err(|_| UNREADABLE)?.is_file() {
        return Err(NOT_FILE);
    }
    let file = File::open(path).map_err(|_| UNREADABLE)?;
    if file.metadata().map_err(|_| UNREADABLE)?.len() > MAX_IMAGE as u64 {
        return Err(TOO_BIG);
    }
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNREADABLE)?;
    Ok(bytes)
}

/// L'image du fichier choisi par « Choisir une image… ».
fn read_image(path: &Path) -> Result<String, &'static str> {
    image_icon(&read_capped(path)?)
}

/// Fichiers essayés d'abord, dans cet ordre.
const DETECTED: [&str; 9] = [
    "favicon.png",
    "favicon.webp",
    "public/favicon.png",
    "public/favicon.webp",
    "app/icon.png",
    "app/icon.webp",
    "src/app/icon.png",
    "src/app/icon.webp",
    "static/favicon.png",
];

/// Pages dont le `<link rel="…icon…">` est lu ensuite.
const PAGES: [&str; 2] = ["index.html", "public/index.html"];

/// Icône trouvée dans le dossier `root` : un fichier de `DETECTED`, sinon le `href` d'icône d'une
/// page de `PAGES`. Seuls comptent un fichier ordinaire sous `root`, atteint sans aucun lien
/// symbolique, et une image valide (comme `image_icon`).
// ponytail: dans l'app, sur un dossier local ; J11 (hôtes distants) la passe au démon.
pub(crate) fn detect(root: &Path) -> Option<String> {
    let root = root.canonicalize().ok()?;
    // Aucun lien suivi, même vers le dépôt : chaque composant vu sans le résoudre (pas d'accès hors
    // du dossier, réseau compris), puis le fichier ordinaire au bout.
    let inside = |rel: &str| -> Option<PathBuf> {
        let mut path = root.clone();
        for part in rel.split('/') {
            path.push(part);
            if path.symlink_metadata().ok()?.file_type().is_symlink() {
                return None;
            }
        }
        let canonical = path.canonicalize().ok()?;
        (canonical.starts_with(&root) && path.symlink_metadata().ok()?.is_file()).then_some(path)
    };
    let image = |rel: &str| encode(&read_capped(&inside(rel)?).ok()?, "file").ok();
    DETECTED.iter().find_map(|rel| image(rel)).or_else(|| {
        PAGES.iter().find_map(|page| {
            let html = read_capped(&inside(page)?).ok()?;
            // ponytail: 8 liens d'icône par page au plus (une page de 256 Kio en tient des
            // milliers, chacun lu jusqu'à 256 Kio) ; relever le plafond si un vrai dépôt en a plus.
            icon_hrefs(&String::from_utf8_lossy(&html))
                .iter()
                .take(8)
                .flat_map(|href| href_candidates(href, page))
                .find_map(|rel| image(&rel))
        })
    })
}

/// `href` de chaque `<link>` dont le `rel` porte le mot `icon` (`icon`, `shortcut icon`, comme Orca ;
/// pas `apple-touch-icon`), dans l'ordre de la page : un `.ico` ou un `.svg` en tête n'arrête pas.
fn icon_hrefs(html: &str) -> Vec<String> {
    // Minuscules ASCII : mêmes positions que `html`.
    let lower = html.to_ascii_lowercase();
    let mut hrefs = Vec::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<link") {
        let start = at + i;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let tag = &lower[start..end];
        if attr(tag, tag, "rel")
            .is_some_and(|rel| rel.split_ascii_whitespace().any(|w| w == "icon"))
            && let Some(href) = attr(tag, &html[start..end], "href")
        {
            hrefs.push(href.to_owned());
        }
        at = end;
    }
    hrefs
}

/// Valeur de l'attribut `name` de la balise `lower` (en minuscules), lue dans `orig`.
fn attr<'a>(lower: &str, orig: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    loop {
        let i = from + lower[from..].find(name)?;
        from = i + name.len();
        let rest = lower[from..].trim_start();
        if !lower[..i].ends_with(|c: char| c.is_ascii_whitespace()) || !rest.starts_with('=') {
            continue;
        }
        let start = lower.len() - rest[1..].trim_start().len();
        let value = &orig[start..];
        return match value.chars().next()? {
            q @ ('"' | '\'') => value[1..].split(q).next(),
            _ => value.split(|c: char| c.is_ascii_whitespace()).next(),
        };
    }
}

/// Chemins relatifs à la racine essayés pour `href`, lu dans la page `page` : à côté de la page
/// (sauf `href` absolu), sous `public/`, puis à la racine. URL, `//hôte` et `..` : aucun.
fn href_candidates(href: &str, page: &str) -> Vec<String> {
    let href = href.trim();
    let scheme = href.split_once(':').is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if href.starts_with("//") || scheme {
        return Vec::new();
    }
    let path = href.split(['?', '#']).next().unwrap_or_default();
    let parts: Vec<&str> = path
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() || parts.contains(&"..") {
        return Vec::new();
    }
    let path = parts.join("/");
    let beside = match page.rsplit_once('/') {
        Some((dir, _)) if !href.starts_with('/') => Some(format!("{dir}/{path}")),
        _ => None,
    };
    let mut out: Vec<String> = beside.into_iter().collect();
    for rel in [format!("public/{path}"), path] {
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

/// `icon_json` des emoji et lettres tapés ; vide : rien de choisi.
fn emoji_icon(text: &str) -> Option<String> {
    let emoji = text.trim();
    (!emoji.is_empty()).then(|| json!({"type": "emoji", "emoji": emoji}).to_string())
}

/// Une ou deux lettres ou chiffres.
fn letters_icon(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect();
    (!text.is_empty()).then(|| json!({"type": "letters", "text": text}).to_string())
}

/// Ce que « Enregistrer » envoie : l'icône et la couleur si elles changent ; rien de changé, rien.
fn request(project: &v1::Project, icon: Option<&str>, color: &str) -> Option<v1::ProjectUpdate> {
    let icon_json = icon.filter(|i| *i != project.icon_json).map(str::to_owned);
    let badge_color = (!color.eq_ignore_ascii_case(&project.badge_color)).then(|| color.into());
    (icon_json.is_some() || badge_color.is_some()).then(|| v1::ProjectUpdate {
        project_id: project.id.clone(),
        icon_json,
        badge_color,
        ..Default::default()
    })
}

/// Dialogue « Icône et couleur » du projet `project`, dont l'icône est cherchée dans `root`.
pub(crate) fn open(
    conn: Arc<Connection>,
    project: &v1::Project,
    root: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| IconDialog::new(conn, project, root, window, cx));
    let spec = form::Spec {
        id: "icon",
        title: "Icône et couleur".into(),
        submit: "Enregistrer",
    };
    form::show(spec, view, window, cx);
}

struct IconDialog {
    conn: Arc<Connection>,
    project: v1::Project,
    emoji: Entity<InputState>,
    letters: Entity<InputState>,
    /// `icon_json` choisi (`""` : par défaut) ; rien : inchangé.
    icon: Option<String>,
    /// Couleur du projet, puis la pastille choisie (`BADGES`), en minuscules.
    color: String,
    /// Icône trouvée dans le dossier du projet.
    detected: Option<String>,
    form: Form,
    focus: bool,
    _subs: [Subscription; 2],
}

impl IconDialog {
    fn new(
        conn: Arc<Connection>,
        project: &v1::Project,
        root: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let current: Value = serde_json::from_str(&project.icon_json).unwrap_or_default();
        let text = |kind: &str, field: &str| {
            let value = current[field].as_str().filter(|_| current["type"] == kind);
            value.unwrap_or_default().to_owned()
        };
        let emoji = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("🦊")
                .default_value(text("emoji", "emoji"))
        });
        let letters = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("AB")
                .default_value(text("letters", "text"))
        });
        let on = |pick: fn(&str) -> Option<String>| {
            move |v: &mut Self,
                  input: &Entity<InputState>,
                  e: &InputEvent,
                  _: &mut Window,
                  cx: &mut Context<Self>| {
                if let InputEvent::Change = e {
                    v.icon = pick(&input.read(cx).value());
                    v.form.error = None;
                    cx.notify();
                }
            }
        };
        let subs = [
            cx.subscribe_in(&emoji, window, on(emoji_icon)),
            cx.subscribe_in(&letters, window, on(letters_icon)),
        ];
        if let Some(root) = root {
            let found = cx.background_executor().spawn(async move { detect(&root) });
            cx.spawn(async move |this, cx| {
                let found = found.await;
                this.update(cx, |v, cx| {
                    v.detected = found;
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        Self {
            conn,
            project: project.clone(),
            emoji,
            letters,
            icon: None,
            color: project.badge_color.to_ascii_lowercase(),
            detected: None,
            form: Form::default(),
            focus: true,
            _subs: subs,
        }
    }

    fn pick(&mut self, icon: String, cx: &mut Context<Self>) {
        self.icon = Some(icon);
        self.form.error = None;
        cx.notify();
    }

    /// « Choisir une image… » : un PNG ou un WebP, lu hors du fil de l'interface.
    fn choose_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = cx
                .background_executor()
                .spawn(async move { read_image(&path) });
            let read = read.await;
            this.update(cx, |v, cx| match read {
                Ok(icon) => v.pick(icon, cx),
                Err(e) => {
                    v.form.error = Some(e.into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

impl FormView for IconDialog {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let Some(req) = request(&self.project, self.icon.as_deref(), &self.color) else {
            return self.form.close(window, cx);
        };
        let conn = self.conn.clone();
        let sent = async move { conn.project_update(req).await.map_err(form::Refusal::from) };
        form::send(
            self,
            "Icône non enregistrée",
            sent,
            |_, _, _| {},
            window,
            cx,
        );
    }
}

impl Render for IconDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus) {
            self.emoji.update(cx, |i, cx| i.focus(window, cx));
        }
        let theme = cx.theme();
        let (muted, light) = (theme.muted_foreground, !theme.mode.is_dark());
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        let shown: Value =
            serde_json::from_str(self.icon.as_deref().unwrap_or(&self.project.icon_json))
                .unwrap_or_default();
        let tone = |orca: &str| {
            hex(if light {
                card::badge_color_light(orca)
            } else {
                card::badge_color(orca)
            })
        };
        let fill = tone(&self.color);
        let emoji_input = self.emoji.clone();
        let palette = Button::new("icon-emoji")
            .label("Emoji…")
            .ghost()
            .debug_selector(|| "icon-emoji".into())
            .on_click(move |_, window, cx| {
                emoji_input.update(cx, |i, cx| i.focus(window, cx));
                // Le champ devient la cible du texte avant que la palette s'ouvre.
                window.defer(cx, |window, _| window.show_character_palette());
            });
        let tiles = ICONS
            .iter()
            .zip(ICON_LABELS)
            .enumerate()
            .map(|(i, ((name, glyph), label))| {
                let on = shown["type"] == "lucide" && shown["name"] == *name;
                let icon = json!({"type": "lucide", "name": name}).to_string();
                Button::new(("icon-tile", i))
                    .icon(*glyph)
                    .ghost()
                    .small()
                    .text_color(fill)
                    .selected(on)
                    .toggled(on)
                    .accessibility_label(label)
                    .tooltip(label)
                    .debug_selector(move || format!("icon-tile-{i}"))
                    .on_click(cx.listener(move |v, _, _, cx| v.pick(icon.clone(), cx)))
            });
        let swatches = BADGES
            .iter()
            .zip(COLOR_NAMES)
            .enumerate()
            .map(|(i, ((orca, ..), name))| {
                let on = self.color.eq_ignore_ascii_case(orca);
                Button::new(("icon-color", i))
                    .ghost()
                    .small()
                    .selected(on)
                    .toggled(on)
                    .accessibility_label(name)
                    .tooltip(name)
                    .debug_selector(move || format!("icon-color-{i}"))
                    .child(div().size(px(14.)).rounded_full().bg(tone(orca)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.color = (*orca).into();
                        cx.notify();
                    }))
            });
        let detected = self.detected.clone().map(|icon| {
            let on = self.icon.as_deref() == Some(icon.as_str());
            Button::new("icon-detected")
                .label("Icône détectée")
                .ghost()
                .selected(on)
                .debug_selector(|| "icon-detected".into())
                .on_click(cx.listener(move |v, _, _, cx| v.pick(icon.clone(), cx)))
        });
        let default_on = self.icon.as_deref() == Some("");
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ces champs.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(label("Emoji"))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.emoji).aria_label("Emoji")),
                    )
                    .child(palette),
            )
            .child(label("Lettres"))
            .child(Input::new(&self.letters).aria_label("Lettres (une ou deux)"))
            .child(label("Icône"))
            .child(h_flex().flex_wrap().gap_1().children(tiles))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("icon-image")
                            .label("Choisir une image…")
                            .ghost()
                            .debug_selector(|| "icon-image".into())
                            .on_click(cx.listener(|v, _, window, cx| v.choose_image(window, cx))),
                    )
                    .children(detected)
                    .child(
                        Button::new("icon-default")
                            .label("Par défaut")
                            .ghost()
                            .selected(default_on)
                            .debug_selector(|| "icon-default".into())
                            .on_click(cx.listener(|v, _, _, cx| v.pick(String::new(), cx))),
                    ),
            )
            .child(label("Couleur"))
            .child(h_flex().flex_wrap().gap_1().children(swatches))
            .children(self.form.error_el("icon", cx))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// PNG de 1 × 1 px.
    pub(crate) const PNG: [u8; 70] = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    fn taken(names: &[&str]) -> HashSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    fn project(id: &str, name: &str, created_at: i64, icon: &str) -> v1::Project {
        v1::Project {
            id: id.into(),
            name: name.into(),
            created_at,
            icon_json: icon.into(),
            ..Default::default()
        }
    }

    fn snap(projects: Vec<v1::Project>) -> v1::ProjectSnapshot {
        v1::ProjectSnapshot {
            projects,
            ..Default::default()
        }
    }

    /// Marques, chaque image normalisée sur-le-champ (la vue le fait en arrière-plan).
    fn all_marks(snap: &v1::ProjectSnapshot) -> HashMap<String, Mark> {
        let images = snap
            .projects
            .iter()
            .filter_map(image_key)
            .map(|k| {
                let image = stored_image(&k.1);
                (k, image)
            })
            .collect();
        marks(snap, &images, &HashMap::new())
    }

    /// Vraie image de `w` × `h` (dégradé), par l'encodeur de la crate `image`.
    fn real(w: u32, h: u32, webp: bool) -> Vec<u8> {
        use image::ImageEncoder as _;
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|i| [i as u8, (i >> 8) as u8, 7, 255])
            .collect();
        let mut out = Vec::new();
        let kind = image::ExtendedColorType::Rgba8;
        if webp {
            image::codecs::webp::WebPEncoder::new_lossless(&mut out)
                .write_image(&pixels, w, h, kind)
                .unwrap();
        } else {
            image::codecs::png::PngEncoder::new(&mut out)
                .write_image(&pixels, w, h, kind)
                .unwrap();
        }
        out
    }

    /// Dimensions d'un PNG rendu par `normalize`.
    fn size_of(png: &[u8]) -> (u32, u32) {
        (
            u32::from_be_bytes(png[16..20].try_into().unwrap()),
            u32::from_be_bytes(png[20..24].try_into().unwrap()),
        )
    }

    fn letters(marks: &HashMap<String, Mark>, id: &str) -> String {
        match &marks[id] {
            Mark::Letters(l) => l.clone(),
            other => panic!("{id} : {other:?}"),
        }
    }

    #[test]
    fn monogram_rules() {
        let none = HashSet::new();
        assert_eq!(monogram("orca", &none), "OR");
        assert_eq!(monogram("orca", &taken(&["OR"])), "OC");
        assert_eq!(monogram("orca", &taken(&["or", "OC"])), "OA");
        assert_eq!(monogram("my-app", &none), "MA");
        assert_eq!(monogram("myApp", &none), "MA");
        assert_eq!(monogram("web3", &none), "W3");
        assert_eq!(monogram("the-platform", &none), "PL");
        assert_eq!(monogram("dev", &none), "DE");
        assert_eq!(monogram("日本", &none), "日");
        assert_eq!(monogram("日本", &taken(&["日"])), "日");
        assert_eq!(monogram("ＡＢＣ", &none), "Ａ");
        assert_eq!(monogram("---", &none), "?");
        assert_eq!(monogram("x", &none), "X");
    }

    /// Le plus ancien choisit d'abord ; l'ordre de l'instantané ne compte pas.
    #[test]
    fn marks_unique_oldest_first() {
        let m = all_marks(&snap(vec![
            project("b", "orchard", 20, ""),
            project("a", "orca", 10, ""),
        ]));
        assert_eq!(
            (letters(&m, "a"), letters(&m, "b")),
            ("OR".into(), "OC".into())
        );
        // Un projet plus récent ne relabellise pas un ancien.
        let m = all_marks(&snap(vec![
            project("b", "orchard", 20, ""),
            project("a", "orca", 10, ""),
            project("c", "orbit", 30, ""),
        ]));
        assert_eq!(letters(&m, "a"), "OR");
        assert_eq!(letters(&m, "b"), "OC");
        assert_eq!(letters(&m, "c"), "OB");
        // Même date : l'identifiant départage.
        let m = all_marks(&snap(vec![
            project("z", "orca", 0, ""),
            project("y", "orca", 0, ""),
        ]));
        assert_eq!(
            (letters(&m, "y"), letters(&m, "z")),
            ("OR".into(), "OC".into())
        );
    }

    /// Image en cours de normalisation : la marque d'avant reste (ses lettres réservées), sinon
    /// aucune, sans lettres prises ; un projet plus récent garde les siennes avant et après.
    #[test]
    fn pending_image_keeps_previous_mark() {
        let icon = image_icon(&PNG).unwrap();
        let s = snap(vec![
            project("a", "orca", 1, &icon),
            project("b", "orchard", 2, ""),
        ]);
        let key = image_key(&s.projects[0]).unwrap();
        let pending = Images::new();
        let m = marks(&s, &pending, &HashMap::new());
        assert!(!m.contains_key("a"), "aucune marque en attendant");
        let before = letters(&m, "b");
        let ready: Images = [(key.clone(), stored_image(&key.1))].into();
        let m = marks(&s, &ready, &m);
        assert!(matches!(m["a"], Mark::Image(_)));
        assert_eq!(letters(&m, "b"), before, "pas de changement à l'arrivée");
        let refused: Images = [(key, None)].into();
        assert!(matches!(marks(&s, &refused, &m)["a"], Mark::Letters(_)));
        // Icône changée : la marque d'avant reste, réservée, jusqu'à l'image.
        let previous = [("a".to_owned(), Mark::Letters("OC".into()))].into();
        let m = marks(&s, &pending, &previous);
        assert_eq!(
            (letters(&m, "a"), letters(&m, "b")),
            ("OC".into(), "OR".into())
        );
    }

    /// Lettres choisies réservées avant tout monogramme, même par un projet plus récent ; emoji,
    /// icône du jeu et image ; `https:` et icône inconnue : lettres.
    #[test]
    fn letters_icon_reserved() {
        let png = image_icon(&PNG).unwrap();
        let m = all_marks(&snap(vec![
            project("old", "orca", 1, ""),
            project("new", "nyris", 2, r#"{"type":"letters","text":"or"}"#),
            project("emoji", "e", 3, r#"{"type":"emoji","emoji":"🦊"}"#),
            project("lucide", "l", 4, r#"{"type":"lucide","name":"Code2"}"#),
            project(
                "unknown",
                "unknown",
                5,
                r#"{"type":"lucide","name":"Nope"}"#,
            ),
            project(
                "web",
                "web",
                6,
                r#"{"type":"image","src":"https://x/y.png"}"#,
            ),
            project("png", "p", 7, &png),
        ]));
        assert_eq!(letters(&m, "new"), "or");
        assert_eq!(letters(&m, "old"), "OC");
        assert_eq!(m["emoji"], Mark::Emoji("🦊".into()));
        assert_eq!(m["lucide"], Mark::Icon(IconName::CodeXml));
        assert_eq!(letters(&m, "unknown"), "UN");
        assert_eq!(letters(&m, "web"), "WE");
        match &m["png"] {
            Mark::Image(image) => {
                assert_eq!(image.format, gpui::ImageFormat::Png);
                assert_eq!(image.format, gpui::ImageFormat::Png);
                assert_eq!(image.bytes, normalize(&PNG).unwrap());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn image_icon_checks_size_and_magic() {
        let mut big = PNG.to_vec();
        big.resize(256 * 1024 + 1, 0);
        assert_eq!(image_icon(&big), Err("Image trop lourde (256 Kio au plus)"));
        big.truncate(256 * 1024);
        assert!(image_icon(&big).is_ok(), "256 Kio tout juste");
        let gif = b"GIF89a\x01\x00\x01\x00";
        assert_eq!(
            image_icon(gif),
            Err("Format non pris en charge (PNG ou WebP)")
        );
        assert_eq!(
            image_icon(&[]),
            Err("Format non pris en charge (PNG ou WebP)")
        );
        let json: serde_json::Value = serde_json::from_str(&image_icon(&PNG).unwrap()).unwrap();
        assert_eq!(json["type"], "image");
        assert_eq!(json["source"], "upload");
        assert!(
            json["src"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,iVBORw0KGgo")
        );
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xedb8_8320
                } else {
                    c >> 1
                };
            }
        }
        !c
    }

    /// PNG de `w` × `h` : `IHDR`, les blocs `extra`, puis l'`IDAT` et l'`IEND` de `PNG` (CRC justes,
    /// le décodeur les vérifie).
    fn png(w: u32, h: u32, extra: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut out = PNG[..8].to_vec();
        let mut ihdr = w.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        for (kind, data) in std::iter::once((b"IHDR", ihdr.as_slice())).chain(extra.iter().copied())
        {
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(&body).to_be_bytes());
        }
        out.extend_from_slice(&PNG[33..]);
        out
    }

    /// WebP fait de ces blocs.
    fn webp(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        for (kind, data) in chunks {
            body.extend_from_slice(*kind);
            body.extend_from_slice(&(data.len() as u32).to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    /// `VP8X` : drapeaux, puis largeur et hauteur moins un sur 24 bits.
    fn vp8x(flags: u8, w: u32, h: u32) -> Vec<u8> {
        let mut d = vec![flags, 0, 0, 0];
        d.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
        d.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
        d
    }

    /// WebP sans perte de 1 × 1 px (en-tête seulement).
    const VP8L: [u8; 5] = [0x2f, 0, 0, 0, 0];

    /// Un WebP est gardé tel que `normalize` le rend : un PNG.
    #[test]
    fn webp_is_normalised_to_png() {
        let webp = &real(3, 2, true);
        let json: serde_json::Value = serde_json::from_str(&image_icon(webp).unwrap()).unwrap();
        let src = json["src"].as_str().unwrap();
        let png = STANDARD
            .decode(src.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert_eq!(size_of(&png), (3, 2));
        assert_eq!(
            image_icon(b"RIFF\x1a\x00\x00\x00WAVE"),
            Err("Format non pris en charge (PNG ou WebP)")
        );
        let m = all_marks(&snap(vec![project(
            "w",
            "w",
            0,
            &image_icon(webp).unwrap(),
        )]));
        assert!(matches!(&m["w"], Mark::Image(i) if i.format == gpui::ImageFormat::Png));
        // Gardé en WebP (import d'Orca) : normalisé à l'affichage.
        let src = format!("data:image/webp;base64,{}", STANDARD.encode(webp));
        let stored = json!({"type": "image", "src": src, "source": "file"}).to_string();
        let image = stored_image(&stored).expect("WebP gardé");
        assert_eq!(image.format, gpui::ImageFormat::Png);
        assert_eq!(size_of(&image.bytes), (3, 2));
    }

    /// Bombe de décompression : dimensions lues dans l'en-tête, 1024 px de côté au plus ; images
    /// animées refusées. À l'envoi comme pour une icône gardée (importée d'Orca).
    #[test]
    fn image_header_refuses_huge_or_animated() {
        let too_wide = Err("Image trop grande (1024 px de côté au plus)");
        assert_eq!(png(1, 1, &[]), PNG);
        let huge = png(2000, 1, &[]);
        assert_eq!(image_icon(&huge), too_wide);
        assert_eq!(image_icon(&png(1, 2000, &[])), too_wide);
        let side = normalize(&real(1024, 1024, false)).expect("1024 px tout juste");
        assert_eq!(size_of(&side), (128, 128));
        assert!(image_icon(&png(1, u32::MAX, &[])).is_err());
        assert_eq!(
            image_icon(&PNG[..20]),
            Err("Image illisible"),
            "en-tête coupé"
        );

        // APNG : `acTL` entre `IHDR` et `IDAT`.
        let apng = png(1, 1, &[(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0])]);
        assert_eq!(image_icon(&apng), Err("Image animée non prise en charge"));

        let mut wide = vec![0x2f];
        wide.extend_from_slice(&1999u32.to_le_bytes());
        let huge_webp = webp(&[(b"VP8X", &vp8x(0, 2000, 1)), (b"VP8L", &wide)]);
        assert_eq!(image_icon(&huge_webp), too_wide);
        let mut lossy = [0u8; 10];
        lossy[3..6].copy_from_slice(&[0x9d, 0x01, 0x2a]);
        lossy[6..8].copy_from_slice(&1500u16.to_le_bytes());
        lossy[8..10].copy_from_slice(&16u16.to_le_bytes());
        assert_eq!(image_icon(&webp(&[(b"VP8 ", &lossy)])), too_wide);
        assert_eq!(image_icon(&webp(&[])), Err("Image illisible"));
        // Animée et bien formée (`VP8X` au drapeau d'animation, `ANIM`, une image `ANMF` de 1 × 1
        // en `VP8L`) : refusée comme telle.
        let mut frame = vec![0u8; 16];
        frame.extend_from_slice(b"VP8L");
        frame.extend_from_slice(&5u32.to_le_bytes());
        frame.extend_from_slice(&VP8L);
        frame.push(0);
        let animated = webp(&[
            (b"VP8X", &vp8x(0x02, 1, 1)),
            (b"ANIM", &[0; 6]),
            (b"ANMF", &frame),
        ]);
        assert_eq!(
            image_icon(&animated),
            Err("Image animée non prise en charge")
        );
        // Blocs d'animation sans le drapeau, ou drapeau sans `ANIM` : refusés aussi (animée, ou
        // illisible pour le décodeur).
        for odd in [
            webp(&[(b"VP8X", &vp8x(0x02, 1, 1))]),
            webp(&[
                (b"VP8X", &vp8x(0, 1, 1)),
                (b"ANIM", &[0; 6]),
                (b"VP8L", &VP8L),
            ]),
            webp(&[(b"VP8L", &VP8L), (b"ANMF", &[0; 16])]),
        ] {
            assert!(image_icon(&odd).is_err());
        }

        // Icône gardée trop grande ou animée : lettres, jamais décodée.
        let stored = |bytes: &[u8]| {
            let src = format!("data:image/png;base64,{}", STANDARD.encode(bytes));
            json!({"type": "image", "src": src, "source": "upload"}).to_string()
        };
        let m = all_marks(&snap(vec![
            project("huge", "huge", 1, &stored(&huge)),
            project("apng", "apng", 2, &stored(&apng)),
        ]));
        assert_eq!(
            (letters(&m, "huge"), letters(&m, "apng")),
            ("HU".into(), "AP".into())
        );
    }

    /// Chaque taille d'un WebP compte (le décodeur lit celle du bloc d'image, pas celle du canevas) :
    /// deux tailles différentes, ou un bloc qui dépasse le fichier, sont refusés.
    #[test]
    fn webp_sizes_must_agree() {
        let unreadable = Err("Image illisible");
        let mut lossy = [0u8; 10];
        lossy[3..6].copy_from_slice(&[0x9d, 0x01, 0x2a]);
        lossy[6..8].copy_from_slice(&16383u16.to_le_bytes());
        lossy[8..10].copy_from_slice(&16383u16.to_le_bytes());
        let lossy = webp(&[(b"VP8X", &vp8x(0, 1, 1)), (b"VP8 ", &lossy)]);
        assert_eq!(image_icon(&lossy), unreadable);
        // VP8L de 1024 × 1024 (largeur et hauteur moins un sur 14 bits).
        let v: u32 = 1023 | (1023 << 14);
        let mut large = vec![0x2f];
        large.extend_from_slice(&v.to_le_bytes());
        let lossless = webp(&[(b"VP8X", &vp8x(0, 1, 1)), (b"VP8L", &large)]);
        assert_eq!(image_icon(&lossless), unreadable);
        let same = webp(&[(b"VP8X", &vp8x(0, 1024, 1024)), (b"VP8L", &large)]);
        assert_eq!(
            frames_fit(&same, (1024, 1024)),
            Ok(()),
            "canevas et image d'accord"
        );
        // Bloc annoncé plus long que le fichier.
        let mut short = webp(&[(b"VP8L", &VP8L)]);
        short[16..20].copy_from_slice(&100u32.to_le_bytes());
        assert_eq!(image_icon(&short), unreadable);
        // Taille lue dans le bloc seulement, pas dans les octets qui le suivent.
        let cut = webp(&[(b"VP8L", &[0x2f, 0]), (b"XXXX", &[0, 0, 0])]);
        assert_eq!(image_icon(&cut), unreadable);
        let cut = webp(&[
            (b"VP8L", &[0x2f, 0]),
            (b"XXXX", &[0, 0, 0]),
            (b"VP8L", &VP8L),
        ]);
        assert!(
            image_icon(&cut).is_err(),
            "en-tête coupé suivi d'une image valide"
        );
        // Sonde de la relecture : `VP8X` vide, 64 Kio de remplissage, puis un `VP8L` de 1 × 1. Le
        // décodeur lit son canevas (65536 × 65281, 17 Go) dans le remplissage.
        let mut filler = vec![0u8; 0xffff];
        filler[0] = 0xff;
        let probe = webp(&[(b"VP8X", &[]), (b"PPPP", &filler), (b"VP8L", &VP8L)]);
        assert!(probe.len() < 256 * 1024);
        assert!(image_icon(&probe).is_err(), "sonde refusée");
    }

    /// « Choisir une image… » sur autre chose qu'un fichier : refusé sans l'ouvrir (une FIFO
    /// bloquerait la lecture).
    #[test]
    fn read_image_refuses_non_files() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_image(dir.path()), Err("Pas un fichier ordinaire"));
        assert_eq!(
            read_image(&dir.path().join("absent.png")),
            Err("Image illisible")
        );
        #[cfg(unix)]
        {
            let fifo = dir.path().join("fifo.png");
            let made = std::process::Command::new("mkfifo").arg(&fifo).status();
            if made.is_ok_and(|s| s.success()) {
                assert_eq!(read_image(&fifo), Err("Pas un fichier ordinaire"));
            }
        }
        let png = dir.path().join("i.png");
        std::fs::write(&png, PNG).unwrap();
        assert!(read_image(&png).is_ok());
    }

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn src(icon: Option<String>) -> Option<(String, String)> {
        let json: serde_json::Value = serde_json::from_str(&icon?).unwrap();
        Some((
            json["src"].as_str()?.to_owned(),
            json["source"].as_str()?.to_owned(),
        ))
    }

    #[test]
    fn detect_prefers_listed_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(detect(root), None);
        let other = real(2, 2, false);
        write(root, "index.html", br#"<link rel="icon" href="logo.png">"#);
        write(root, "logo.png", &other);
        write(root, "public/favicon.png", &PNG);
        let want = image_icon(&PNG).unwrap();
        let want = src(Some(want)).unwrap().0;
        assert_eq!(src(detect(root)), Some((want, "file".into())));
        // Fichier listé absent ou invalide : le `href` d'`index.html`.
        write(root, "public/favicon.png", b"GIF89a");
        let (found, source) = src(detect(root)).unwrap();
        assert_eq!(source, "file");
        assert_eq!(found, src(Some(image_icon(&other).unwrap())).unwrap().0);
    }

    /// Premier `href` d'icône en `.ico` ou `.svg` : le suivant, un PNG, est essayé.
    #[test]
    fn detect_tries_every_icon_link() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let page = br#"<link rel="icon" href="favicon.ico"><link rel="icon" href="logo.svg">
            <link rel="icon" type="image/png" href="logo.png">"#;
        write(root, "index.html", page);
        write(root, "favicon.ico", b"\0\0\x01\0");
        write(root, "logo.svg", b"<svg/>");
        write(root, "logo.png", &PNG);
        let want = src(Some(image_icon(&PNG).unwrap())).unwrap().0;
        assert_eq!(src(detect(root)), Some((want, "file".into())));
    }

    /// 8 liens d'icône lus par page au plus (T12 M6) : un PNG valide en 9ᵉ n'est pas trouvé, en 8ᵉ
    /// il l'est.
    #[test]
    fn detect_reads_at_most_eight_icon_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "logo.png", &PNG);
        let page = |good_at: usize| {
            let links: String = (1..=good_at)
                .map(|i| match i == good_at {
                    true => r#"<link rel="icon" href="logo.png">"#.to_owned(),
                    false => format!(r#"<link rel="icon" href="absent-{i}.png">"#),
                })
                .collect();
            write(root, "index.html", links.as_bytes());
        };
        page(9);
        assert_eq!(detect(root), None);
        page(8);
        assert!(detect(root).is_some());
    }

    #[test]
    fn detect_rejects_escaping_href() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("r");
        write(dir.path(), "x.png", &PNG);
        for href in [
            "../x.png",
            "/../x.png",
            "https://a.test/x.png",
            "//a.test/x.png",
        ] {
            write(
                &root,
                "index.html",
                format!(r#"<link rel="icon" href="{href}">"#).as_bytes(),
            );
            assert_eq!(detect(&root), None, "{href}");
        }
        // `href` relatif à `public/index.html`, puis à la racine.
        write(
            &root,
            "public/index.html",
            br#"<link href="/img/i.png" rel="shortcut icon">"#,
        );
        std::fs::remove_file(root.join("index.html")).unwrap();
        write(&root, "img/i.png", &PNG);
        assert!(detect(&root).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn detect_ignores_symlink_out_of_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("r");
        write(dir.path(), "secret.png", &PNG);
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.png"), root.join("favicon.png"))
            .unwrap();
        assert_eq!(detect(&root), None);
        write(
            &root,
            "index.html",
            br#"<link rel="icon" href="favicon.png">"#,
        );
        assert_eq!(detect(&root), None);
        // Lien qui reste dans le dépôt : refusé aussi, aucun lien n'est suivi.
        std::fs::remove_file(root.join("favicon.png")).unwrap();
        write(&root, "real/favicon.png", &PNG);
        std::os::unix::fs::symlink(root.join("real"), root.join("public")).unwrap();
        assert_eq!(detect(&root), None);
        std::fs::remove_file(root.join("index.html")).unwrap();
        write(&root, "favicon.png", &PNG);
        assert!(detect(&root).is_some(), "fichier ordinaire");
    }

    /// Bombe `iCCP` de la relecture 2 : PNG de 1 × 1 dont le profil se gonfle à 250 Mio, sous les
    /// 256 Kio. Acceptée, mais `max_alloc` borne le gonflement et le PNG rendu n'a plus de profil.
    #[test]
    fn iccp_bomb_is_normalised() {
        use image::ImageEncoder as _;
        let mut bomb = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut bomb);
        encoder.set_icc_profile(vec![0; 250 * 1024 * 1024]).unwrap();
        encoder
            .write_image(&[1, 2, 3, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        assert!(bomb.len() <= 256 * 1024, "{} octets", bomb.len());
        assert!(bomb.windows(4).any(|w| w == b"iCCP"));
        let png = normalize(&bomb).expect("profil gonflé : accepté, normalisé");
        assert!(!png.windows(4).any(|w| w == b"iCCP"), "profil retiré");
        assert_eq!(size_of(&png), (1, 1));
        let json: serde_json::Value = serde_json::from_str(&image_icon(&bomb).unwrap()).unwrap();
        assert!(
            json["src"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }

    /// Jamais plus de 128 px de côté, proportions gardées ; une petite image n'est pas agrandie.
    #[test]
    fn normalised_fits_128() {
        for (w, h, want) in [
            (1024, 256, (128, 32)),
            (200, 1000, (26, 128)),
            (128, 128, (128, 128)),
            (3, 5, (3, 5)),
        ] {
            for webp in [false, true] {
                let png = normalize(&real(w, h, webp)).unwrap();
                assert!(png.starts_with(&PNG_MAGIC));
                assert_eq!(size_of(&png), want, "{w} × {h}, WebP : {webp}");
            }
        }
    }

    /// Emoji et lettres tapés ; seuls l'icône et la couleur changées sont envoyées.
    #[test]
    fn dialog_request() {
        assert_eq!(emoji_icon("  "), None);
        assert_eq!(
            emoji_icon(" 🦊 ").as_deref(),
            Some(r#"{"type":"emoji","emoji":"🦊"}"#)
        );
        assert_eq!(letters_icon("-"), None);
        assert_eq!(
            letters_icon("a-b-c").as_deref(),
            Some(r#"{"type":"letters","text":"ab"}"#)
        );
        let p = v1::Project {
            id: "p".into(),
            badge_color: "#EF4444".into(),
            icon_json: r#"{"type":"lucide","name":"Bot"}"#.into(),
            ..Default::default()
        };
        // Rien de changé : aucune requête.
        assert_eq!(request(&p, None, "#ef4444"), None);
        assert_eq!(request(&p, Some(&p.icon_json), "#EF4444"), None);
        let req = request(&p, Some(&p.icon_json), "#737373").unwrap();
        assert_eq!(req.icon_json, None);
        assert_eq!(req.badge_color.as_deref(), Some("#737373"));
        // « Par défaut » : l'icône est effacée.
        assert_eq!(
            request(&p, Some(""), "#ef4444")
                .unwrap()
                .icon_json
                .as_deref(),
            Some("")
        );
    }

    /// Chaque icône du jeu est servie par les assets de Nyris.
    #[test]
    fn icons_are_served() {
        use gpui::AssetSource as _;
        let names: HashSet<&str> = ICONS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names.len(), ICONS.len(), "noms uniques");
        for (name, icon) in ICONS {
            let svg = nyris_ui::NyrisAssets.load(&icon.path()).unwrap();
            assert!(svg.is_some_and(|s| !s.is_empty()), "{name} non servie");
        }
    }
}

/// Le dialogue « Icône et couleur » branché, sur un vrai démon.
#[cfg(all(test, unix))]
mod daemon_tests {
    use gpui::{Modifiers, TestAppContext};

    use super::*;
    use crate::commands::ChangeProjectIcon;
    use crate::sidebar::view::daemon_tests::with_repo;
    use crate::test_support::{Harness, frame, wait};

    fn click(h: &mut Harness, selector: &'static str) {
        let b = h.cx.debug_bounds(selector).expect(selector);
        h.cx.simulate_click(b.center(), Modifiers::none());
        frame(h.cx);
    }

    /// Icône cherchée dans l'espace racine du projet (« Icône détectée ») ; une tuile cliquée puis
    /// « Enregistrer » : relue au démon. Rouvert et enregistré sans rien changer : fermé, l'icône
    /// reste.
    #[gpui::test]
    fn icon_dialog_wiring(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, project, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let path = shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot().unwrap();
            snap.workspaces
                .iter()
                .find(|w| w.id == root)
                .unwrap()
                .path
                .clone()
        });
        std::fs::write(Path::new(&path).join("favicon.png"), tests::PNG).unwrap();
        let conn = h.conn.clone();
        let stored = move |h: &mut Harness| {
            let conn = conn.clone();
            let snap = h.block(async move { conn.project_list().await }).unwrap();
            let p = snap.projects.into_iter().find(|p| p.id == project);
            p.unwrap().icon_json
        };
        let tile = json!({"type": "lucide", "name": ICONS[0].0}).to_string();

        h.cx.dispatch_action(ChangeProjectIcon);
        wait(&mut h, "icône détectée", |h| {
            h.cx.debug_bounds("icon-detected").is_some()
        });
        click(&mut h, "icon-tile-0");
        click(&mut h, "icon-submit");
        wait(&mut h, "icône enregistrée", |h| stored(h) == tile);
        wait(&mut h, "dialogue fermé", |h| {
            h.cx.debug_bounds("icon-submit").is_none()
        });

        h.cx.dispatch_action(ChangeProjectIcon);
        wait(&mut h, "rouvert", |h| {
            h.cx.debug_bounds("icon-submit").is_some()
        });
        click(&mut h, "icon-submit");
        wait(&mut h, "fermé sans changement", |h| {
            h.cx.debug_bounds("icon-submit").is_none()
        });
        assert_eq!(stored(&mut h), tile);
    }
}
