//! Diff d'une image : « Avant » et « Après » lus par `GitBlobGet` (côtés du patch), côte à côte ou
//! empilés, avec dimensions et taille ; un côté absent le dit.

use std::sync::Arc;

use gpui::{
    Context, ImageFormat, IntoElement, ParentElement, Render, Styled, Window, div, img, prelude::*,
};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use nyris_ui::zoom::scaled;

use crate::source_control::size_text;

/// Hauteur maximale d'une image montrée.
const MAX_HEIGHT: f32 = 320.;

/// Un côté de l'image.
#[derive(Clone)]
pub(crate) enum Side {
    Loading,
    Absent,
    Shown {
        image: Arc<gpui::Image>,
        dims: Option<(u32, u32)>,
        size: u64,
    },
    Text(String),
}

pub(crate) struct ImageDiff {
    leaf: String,
    pub(crate) sides: [Side; 2],
    pub(crate) split: bool,
}

/// Format gpui de l'extension de `path` (svg compris) ; `None` : inconnu.
fn format_of(path: &str) -> Option<ImageFormat> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        "svg" => ImageFormat::Svg,
        _ => return None,
    })
}

/// Pixels au plus d'une image décodée (largeur × hauteur) : au-delà, une bombe de décompression.
const MAX_PIXELS: u64 = 40_000_000;
/// Côté le plus long d'un svg rastérisé.
const SVG_MAX_SIDE: f32 = 4096.;

/// Largeur et hauteur lues dans l'en-tête (formats décodables par `image`).
fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// Options de lecture d'un svg du dépôt : aucun `href` externe n'est jamais suivi (fichier local, ou
/// chemin UNC sous Windows qui livrerait l'identité NTLM) ; `seen` voit chacun. Aucune image `data:`
/// non plus : un raster embarqué serait décodé sans budget ; l'aperçu le perd.
fn svg_options<'a>(seen: impl Fn(&str) + Send + Sync + 'a) -> usvg::Options<'a> {
    let mut opt = usvg::Options::default();
    opt.image_href_resolver.resolve_string = Box::new(move |href, _| {
        seen(href);
        None
    });
    opt.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    opt
}

/// svg rastérisé par `resvg` en png, côté le plus long borné à `SVG_MAX_SIDE` ; gpui ne voit que ce
/// png. Rend aussi la taille déclarée. svgz (gzip) refusé avant tout : `from_str` ne décompresse
/// jamais ; le texte est borné par le démon (`BLOB_MAX`).
fn rasterize_svg(data: &[u8], opt: &usvg::Options) -> Option<(Vec<u8>, (u32, u32))> {
    if data.starts_with(&[0x1f, 0x8b]) {
        return None;
    }
    let tree = usvg::Tree::from_str(std::str::from_utf8(data).ok()?, opt).ok()?;
    let size = tree.size();
    let scale = (SVG_MAX_SIDE / size.width().max(size.height())).min(1.);
    let (w, h) = (
        (size.width() * scale).ceil().max(1.) as u32,
        (size.height() * scale).ceil().max(1.) as u32,
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let dims = (size.width().round() as u32, size.height().round() as u32);
    Some((pixmap.encode_png().ok()?, dims))
}

/// Côté montré pour le blob `data` (`size` octets) du fichier `path`. Une image dont l'en-tête est
/// illisible, ou de plus de `MAX_PIXELS`, n'est jamais décodée ; gif et webp : première image seule,
/// réencodée en png ; svg : rastérisé ici.
pub(crate) fn prepare(path: &str, data: Vec<u8>, size: u64) -> Side {
    let too_large = || Side::Text(format!("Image trop volumineuse ({})", size_text(size)));
    let Some(format) = format_of(path) else {
        return Side::Text(size_text(size));
    };
    let shown = |format, bytes, dims| Side::Shown {
        image: Arc::new(gpui::Image::from_bytes(format, bytes)),
        dims: Some(dims),
        size,
    };
    if format == ImageFormat::Svg {
        return match rasterize_svg(&data, &svg_options(|_| {})) {
            Some((png, dims)) => shown(ImageFormat::Png, png, dims),
            None => Side::Text("Image illisible".into()),
        };
    }
    let Some((w, h)) = dimensions(&data) else {
        return Side::Text("Image illisible".into());
    };
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return too_large();
    }
    if matches!(format, ImageFormat::Gif | ImageFormat::Webp) {
        // `load_from_memory` ne décode que la première image d'une animation.
        let mut png = Vec::new();
        let first = image::load_from_memory(&data)
            .and_then(|i| i.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png));
        return match first {
            Ok(()) => shown(ImageFormat::Png, png, (w, h)),
            Err(_) => Side::Text("Image illisible".into()),
        };
    }
    shown(format, data, (w, h))
}

/// Légende d'un côté : « 2 × 3 px · 70 o ».
pub(crate) fn caption(side: &Side) -> String {
    match side {
        Side::Loading => "Chargement…".into(),
        Side::Absent => "(absent)".into(),
        Side::Text(t) => t.clone(),
        Side::Shown { dims, size, .. } => match dims {
            Some((w, h)) => format!("{w} × {h} px · {}", size_text(*size)),
            None => size_text(*size),
        },
    }
}

impl ImageDiff {
    /// Les deux côtés de `patch` demandés : ancien (`old_rev`, `old_path` ou le chemin), nouveau
    /// (`new_rev`, le chemin) ; un côté sans blob est absent, rien n'est demandé.
    pub(crate) fn new(
        leaf: String,
        conn: Arc<Connection>,
        workspace: &str,
        old_path: Option<&str>,
        patch: &v1::DiffPatch,
        split: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let wanted = [
            (!patch.old_blob.is_empty()).then(|| {
                let path = old_path.unwrap_or(&patch.path).to_owned();
                (patch.old_rev.clone(), path)
            }),
            (!patch.new_blob.is_empty()).then(|| (patch.new_rev.clone(), patch.path.clone())),
        ];
        let mut sides = [Side::Absent, Side::Absent];
        for (ix, want) in wanted.into_iter().enumerate() {
            let Some((rev, path)) = want else {
                continue;
            };
            sides[ix] = Side::Loading;
            let req = v1::GitBlobGet {
                workspace_id: workspace.to_owned(),
                rev_or_stage: rev,
                path: path.clone(),
                max_bytes: 0,
            };
            let conn = conn.clone();
            let task = crate::sidebar::call(cx, async move { conn.git_blob_get(req).await });
            cx.spawn(async move |this, cx| {
                let side = match task.await {
                    Ok(b) if b.too_large => {
                        Side::Text(format!("Image trop volumineuse ({})", size_text(b.size)))
                    }
                    Ok(b) => {
                        let work = async move { prepare(&path, b.data, b.size) };
                        cx.background_spawn(work).await
                    }
                    Err(e) => Side::Text(crate::source_control::error_text(&e)),
                };
                this.update(cx, |d, cx| {
                    d.sides[ix] = side;
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        Self { leaf, sides, split }
    }

    pub(crate) fn set_split(&mut self, split: bool, cx: &mut Context<Self>) {
        self.split = split;
        cx.notify();
    }
}

impl Render for ImageDiff {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let max_h = scaled(MAX_HEIGHT, cx);
        let column = |label: &'static str, side: &Side, ix: usize| {
            let selector = format!("diff-image-{ix}-{}", self.leaf);
            v_flex()
                .debug_selector(move || selector)
                .flex_1()
                .min_w_0()
                .gap_1()
                .p_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .children(match side {
                    Side::Shown { image, .. } => Some(img(image.clone()).max_h(max_h).max_w_full()),
                    _ => None,
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(caption(side)),
                )
        };
        let (before, after) = (
            column("Avant", &self.sides[0], 0),
            column("Après", &self.sides[1], 1),
        );
        match self.split {
            true => h_flex()
                .items_start()
                .size_full()
                .child(before)
                .child(after)
                .into_any_element(),
            false => v_flex()
                .size_full()
                .child(before)
                .child(after)
                .into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::until;
    use crate::diff::tests::{LEAF, diff_fake_with, tab};

    /// png RGBA de `w` × `h`.
    fn png(w: u32, h: u32) -> Vec<u8> {
        use image::ImageEncoder as _;
        let mut out = Vec::new();
        let pixels = vec![0u8; (w * h * 4) as usize];
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(&pixels, w, h, image::ExtendedColorType::Rgba8)
            .unwrap();
        out
    }

    /// svg du dépôt : un `href` vers un fichier local ou un partage UNC n'est jamais résolu (le
    /// résolveur le voit et refuse) ; le svg est quand même rastérisé.
    #[test]
    fn svg_hrefs_never_resolved() {
        use std::sync::Mutex;
        for href in ["file:///etc/passwd", r"\\host\share\x.png"] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><image href="{href}" width="4" height="2"/></svg>"#
            );
            let seen = Mutex::new(Vec::new());
            let opt = svg_options(|h| seen.lock().unwrap().push(h.to_owned()));
            let (png, dims) = rasterize_svg(svg.as_bytes(), &opt).expect("rastérisé");
            drop(opt);
            assert_eq!(seen.into_inner().unwrap(), [href]);
            assert_eq!(dims, (4, 2));
            assert_eq!(dimensions(&png), Some((4, 2)));
        }
        let side = prepare(
            "logo.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"/>"#.to_vec(),
            60,
        );
        assert!(matches!(&side, Side::Shown { image, .. } if image.format == ImageFormat::Png));
    }

    /// CRC-32 (png, gzip).
    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |mut c, &b| {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xedb8_8320
                } else {
                    c >> 1
                };
            }
            c
        })
    }

    /// En-tête png de 10 000 × 5 000 (50 Mpx), sans les pixels.
    fn bomb_png() -> Vec<u8> {
        let mut header = png(1, 1);
        // IHDR : largeur puis hauteur, octets 16 à 24, puis son CRC (type et données, 12 à 29).
        header[16..20].copy_from_slice(&10_000u32.to_be_bytes());
        header[20..24].copy_from_slice(&5_000u32.to_be_bytes());
        let crc = crc32(&header[12..29]);
        header[29..33].copy_from_slice(&crc.to_be_bytes());
        header
    }

    /// png embarqué en `data:` (une bombe) : jamais retenu, donc jamais décodé ; le svg reste
    /// rastérisé sans lui.
    #[test]
    fn svg_embedded_raster_dropped() {
        let href: String = bomb_png().iter().map(|b| format!("%{b:02X}")).collect();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><image href="data:image/png,{href}" width="4" height="2"/></svg>"#
        );
        let tree = usvg::Tree::from_str(&svg, &svg_options(|_| {})).unwrap();
        assert!(tree.root().children().is_empty());
        let side = prepare("logo.svg", svg.into_bytes(), 60);
        assert!(matches!(&side, Side::Shown { image, .. } if image.format == ImageFormat::Png));
    }

    /// svgz (gzip) au nom `.svg` : refusé avant toute décompression.
    #[test]
    fn svgz_never_decompressed() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"/>"#;
        // gzip à un bloc deflate stocké : en-tête, bloc final, CRC et taille.
        let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 1];
        let len = svg.len() as u16;
        gz.extend(len.to_le_bytes());
        gz.extend((!len).to_le_bytes());
        gz.extend(svg);
        gz.extend(crc32(svg).to_le_bytes());
        gz.extend((svg.len() as u32).to_le_bytes());
        assert_eq!(caption(&prepare("bombe.svg", gz, 90)), "Image illisible");
    }

    /// Bombe : un en-tête png de 10 000 × 5 000 (50 Mpx) n'est jamais décodé ; en-tête illisible :
    /// refusé ; gif : première image réencodée en png.
    #[test]
    fn image_budget_refuses_bombs() {
        let header = bomb_png();
        assert_eq!(dimensions(&header), Some((10_000, 5_000)));
        let side = prepare("big.png", header, 70);
        assert_eq!(caption(&side), "Image trop volumineuse (70 o)");
        assert_eq!(
            caption(&prepare("x.png", b"pas une image".to_vec(), 13)),
            "Image illisible"
        );
        let mut gif = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut gif);
            for _ in 0..2 {
                let frame = image::Frame::new(image::RgbaImage::new(2, 3));
                enc.encode_frame(frame).unwrap();
            }
        }
        let side = prepare("a.gif", gif, 40);
        assert!(matches!(&side, Side::Shown { image, .. } if image.format == ImageFormat::Png));
        assert!(caption(&side).starts_with("2 × 3 px"));
    }

    /// png de 2 × 3 modifié : deux `GitBlobGet` (index, puis worktree), « 2 × 3 px » sous chacun.
    #[gpui::test]
    fn image_before_after(cx: &mut TestAppContext) {
        let data = png(2, 3);
        let patch = v1::DiffPatch {
            path: "logo.png".into(),
            old_blob: "a".repeat(40),
            new_blob: "b".repeat(40),
            old_rev: ":0".into(),
            new_rev: String::new(),
            body: Some(v1::diff_patch::Body::Binary(v1::DiffBinary {
                old_size: data.len() as u64,
                new_size: data.len() as u64,
                image: true,
                ..Default::default()
            })),
            ..Default::default()
        };
        let blob = response::Result::Blob(v1::Blob {
            size: data.len() as u64,
            data: data.clone(),
            ..Default::default()
        });
        let leaf = LEAF.replace("src/app.rs", "logo.png");
        let d = diff_fake_with(
            cx,
            &leaf,
            vec![
                ("GitDiffFile", response::Result::DiffPatch(patch)),
                ("GitBlobGet", blob.clone()),
                ("GitBlobGet", blob),
            ],
        );
        let t = tab(cx, &d);
        until(cx, "deux côtés", |cx| {
            t.read_with(cx, |t, cx| {
                t.images.as_ref().is_some_and(|i| {
                    i.read(cx)
                        .sides
                        .iter()
                        .all(|s| matches!(s, Side::Shown { .. }))
                })
            })
        });
        let gets = d.fake.sent(|m| match m {
            Method::GitBlobGet(g) => Some((g.rev_or_stage.clone(), g.path.clone())),
            _ => None,
        });
        assert_eq!(
            gets,
            [
                (":0".to_owned(), "logo.png".to_owned()),
                (String::new(), "logo.png".to_owned())
            ]
        );
        let captions: Vec<String> = t.read_with(cx, |t, cx| {
            t.images
                .as_ref()
                .unwrap()
                .read(cx)
                .sides
                .iter()
                .map(caption)
                .collect()
        });
        assert!(
            captions.iter().all(|c| c.starts_with("2 × 3 px")),
            "{captions:?}"
        );
    }
}
