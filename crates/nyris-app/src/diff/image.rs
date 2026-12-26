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

/// Largeur et hauteur lues dans l'en-tête (formats décodables par `image`) ; svg : `None`.
fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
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
                let got = task.await;
                this.update(cx, |d, cx| {
                    d.sides[ix] = match got {
                        Ok(b) if b.too_large => {
                            Side::Text(format!("Image trop volumineuse ({})", size_text(b.size)))
                        }
                        Ok(b) => match format_of(&path) {
                            Some(format) => Side::Shown {
                                dims: dimensions(&b.data),
                                size: b.size,
                                image: Arc::new(gpui::Image::from_bytes(format, b.data)),
                            },
                            None => Side::Text(size_text(b.size)),
                        },
                        Err(e) => Side::Text(crate::source_control::error_text(&e)),
                    };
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
