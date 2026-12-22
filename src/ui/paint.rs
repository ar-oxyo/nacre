//! Pinceau en unités logiques : l'échelle de l'écran est appliquée ici et nulle part ailleurs.

use super::icons::Icon;
use super::text::{Line, Text};
use super::theme::Rgba;
use resvg::usvg;
use std::collections::HashMap;
use tiny_skia::{Color, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, Shader, SpreadMode, Transform};

/// Un peu plus que 400 : le texte clair sur fond noir paraît plus maigre qu'il ne l'est.
pub const REGULAR: u16 = 440;
pub const MEDIUM: u16 = 500;
pub const SEMIBOLD: u16 = 600;

/// Ce qui survit d'une image à l'autre : polices et icônes d'applications déjà décodées.
pub struct Assets {
    pub text: Text,
    icons: HashMap<(String, u32), Option<Pixmap>>,
}

impl Assets {
    pub fn new(font: &str) -> Self {
        Self { text: Text::new(font), icons: HashMap::new() }
    }

    pub fn forget_icons(&mut self) {
        self.icons.clear();
    }
}

pub struct Painter<'a> {
    pub pixmap: Pixmap,
    pub assets: &'a mut Assets,
    scale: f32,
}

pub fn solid([r, g, b, a]: Rgba) -> Paint<'static> {
    Paint { shader: Shader::SolidColor(Color::from_rgba8(r, g, b, a)), anti_alias: true, ..Default::default() }
}

/// Rectangle arrondi, en pixels.
pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // Rapport d'une courbe de Bézier qui suit un quart de cercle.
    let k = r * 0.5523;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish()
}

impl<'a> Painter<'a> {
    pub fn new(assets: &'a mut Assets, w: f32, h: f32, scale: f32) -> Self {
        let pixmap = Pixmap::new((w * scale).ceil().max(1.0) as u32, (h * scale).ceil().max(1.0) as u32).expect("taille bornée");
        Self { pixmap, assets, scale }
    }

    /// Aligne sur le pixel physique, pour des bords nets à 125 %.
    fn px(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba) {
        let (px, py) = (self.px(x), self.px(y));
        if let Some(path) = round_rect(px, py, (w * self.scale).round().max(1.0), (h * self.scale).round().max(1.0), r * self.scale) {
            self.pixmap.fill_path(&path, &solid(color), FillRule::Winding, Transform::identity(), None);
        }
    }

    /// Jauge : un rail discret et sa part remplie, seule à porter l'accent nacré.
    #[allow(clippy::too_many_arguments)]
    pub fn gauge(&mut self, x: f32, cy: f32, w: f32, h: f32, value: f32, rail: Rgba, pearl: [Rgba; 3]) {
        self.rect(x, cy - h / 2.0, w, h, h / 2.0, rail);
        let filled = w * value.clamp(0.0, 1.0);
        if filled < 0.5 {
            return;
        }
        let (x0, x1) = (self.px(x), self.px(x + w));
        let stops = (0..3).map(|i| {
            let [r, g, b, a] = pearl[i];
            GradientStop::new(i as f32 / 2.0, Color::from_rgba8(r, g, b, a))
        });
        let shader = LinearGradient::new(Point::from_xy(x0, 0.0), Point::from_xy(x1, 0.0), stops.collect(), SpreadMode::Pad, Transform::identity());
        let height = (h * self.scale).round().max(1.0);
        if let (Some(shader), Some(path)) = (shader, round_rect(x0, self.px(cy - h / 2.0), (filled * self.scale).max(height), height, height / 2.0)) {
            let paint = Paint { shader, anti_alias: true, ..Default::default() };
            self.pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn icon(&mut self, icon: Icon, x: f32, cy: f32, size: f32, color: Rgba) {
        if let Ok(tree) = usvg::Tree::from_str(&icon.svg(color), &usvg::Options::default(), &usvg::Resolvers::default()) {
            let s = size * self.scale / 16.0;
            let t = Transform::from_scale(s, s).post_translate(self.px(x), self.px(cy - size / 2.0));
            resvg::render(&tree, t, &mut self.pixmap.as_mut());
        }
    }

    pub fn line(&mut self, s: &str, size: f32, weight: u16, max: f32) -> Line {
        self.assets.text.line(s, size * self.scale, weight, max * self.scale)
    }

    pub fn width(&self, line: &Line) -> f32 {
        line.width / self.scale
    }

    pub fn put(&mut self, line: &Line, x: f32, cy: f32, color: Rgba) {
        let x = self.px(x);
        self.assets.text.draw(line, &mut self.pixmap.as_mut(), x, cy * self.scale, color);
    }

    /// Texte à gauche ; rend sa largeur.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &str, x: f32, cy: f32, size: f32, weight: u16, max: f32, color: Rgba) -> f32 {
        let l = self.line(s, size, weight, max);
        self.put(&l, x, cy, color);
        self.width(&l)
    }

    /// Texte aligné à droite sur `right` ; rend sa largeur.
    #[allow(clippy::too_many_arguments)]
    pub fn text_right(&mut self, s: &str, right: f32, cy: f32, size: f32, weight: u16, max: f32, color: Rgba) -> f32 {
        let l = self.line(s, size, weight, max);
        let w = self.width(&l);
        self.put(&l, right - w, cy, color);
        w
    }

    /// Image carrée aux coins arrondis.
    pub fn image(&mut self, img: &crate::state::Image, x: f32, y: f32, size: f32, radius: f32) {
        let Some(src) = tiny_skia::PixmapRef::from_bytes(&img.pixels, img.size, img.size) else { return };
        let (px, py, ps) = (self.px(x), self.px(y), (size * self.scale).round());
        let s = ps / img.size as f32;
        let shader = tiny_skia::Pattern::new(src, SpreadMode::Pad, FilterQuality::Bicubic, 1.0, Transform::from_scale(s, s).post_translate(px, py));
        if let Some(path) = round_rect(px, py, ps, ps, radius * self.scale) {
            let paint = Paint { shader, anti_alias: true, ..Default::default() };
            self.pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    /// Icône d'application, en gris tant qu'elle n'est pas survolée. Faux si elle est illisible.
    pub fn app_icon(&mut self, file: &str, x: f32, y: f32, size: f32, color: bool) -> bool {
        let px = (size * self.scale).round() as u32;
        let icon = self.assets.icons.entry((file.to_string(), px)).or_insert_with(|| load_icon(file, px));
        let Some(icon) = icon else { return false };
        let (x, y) = ((x * self.scale).round() as i32, (y * self.scale).round() as i32);
        let paint = PixmapPaint::default();
        if color {
            self.pixmap.draw_pixmap(x, y, icon.as_ref(), &paint, Transform::identity(), None);
        } else {
            let mut gray = icon.clone();
            for p in gray.data_mut().as_chunks_mut::<4>().0 {
                // Luminance relevée : une icône sombre resterait invisible sur le noir.
                let l = (u32::from(p[0]) * 54 + u32::from(p[1]) * 183 + u32::from(p[2]) * 19) / 256;
                let l = (l * 3 / 4 + u32::from(p[3]) / 5).min(u32::from(p[3])) as u8;
                p[..3].fill(l);
            }
            self.pixmap.draw_pixmap(x, y, gray.as_ref(), &paint, Transform::identity(), None);
        }
        true
    }
}

fn load_icon(file: &str, px: u32) -> Option<Pixmap> {
    let data = std::fs::read(file).ok().filter(|d| d.len() < 4 << 20)?;
    let mut out = Pixmap::new(px, px)?;
    if file.ends_with(".svg") {
        // Aucun fichier lié n'est suivi : une icône ne doit rien lire d'autre qu'elle-même.
        let tree = usvg::Tree::from_data_nested(&data, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
        let s = px as f32 / tree.size().width().max(tree.size().height());
        resvg::render(&tree, Transform::from_scale(s, s), &mut out.as_mut());
    } else {
        let img = decode(&data, px)?;
        out.data_mut().copy_from_slice(&img.pixels);
    }
    Some(out)
}

/// Décode puis réduit en carré de `px`, avec des dimensions et une mémoire bornées.
pub fn decode(data: &[u8], px: u32) -> Option<crate::state::Image> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let mut rgba = img.resize_to_fill(px, px, image::imageops::FilterType::Triangle).into_rgba8();
    for p in rgba.pixels_mut() {
        let a = u32::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = (u32::from(*c) * a / 255) as u8;
        }
    }
    Some(crate::state::Image { size: px, pixels: rgba.into_raw() })
}

/// Silhouette du notch, en pixels : collée au bord haut, reliée à lui par deux congés.
#[derive(Debug, Clone, Copy)]
pub struct Shell {
    pub x: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub ear: f32,
}

impl Shell {
    /// Retrait du bord gauche à la hauteur `y` : négatif dans le congé, positif dans l'arrondi.
    fn inset(&self, y: f32) -> f32 {
        let r = self.radius.min(self.w / 2.0).min((self.h - self.ear).max(0.0));
        let arc = |r: f32, d: f32| r - (r * r - d * d).max(0.0).sqrt();
        if y < self.ear {
            -arc(self.ear, self.ear - y)
        } else if y > self.h - r {
            arc(r, y - (self.h - r))
        } else {
            0.0
        }
    }
}

/// Un calque et son opacité, centré sur la coque et collé en haut.
pub struct Sheet<'a> {
    pub pixmap: &'a Pixmap,
    pub opacity: f32,
}

/// Compose l'image finale : coque opaque, puis calques, découpés par la silhouette.
///
/// Écrit à la main parce que c'est le seul chemin parcouru à chaque image. La coque étant
/// opaque, seuls quelques pixels par ligne ont besoin d'un bord lissé.
pub fn compose(canvas: &mut [u8], width: usize, shell: Shell, body: Rgba, sheets: &[Sheet]) {
    const SUB: usize = 4;
    let height = (canvas.len() / 4 / width).min(shell.h.ceil().max(0.0) as usize);
    let body = [body[0], body[1], body[2], 255];
    for y in 0..height {
        // Bord gauche sur quatre sous-lignes ; le droit en est le miroir.
        let edges: [Option<(f32, f32)>; SUB] = std::array::from_fn(|i| {
            let sy = y as f32 + (i as f32 + 0.5) / SUB as f32;
            let inset = shell.inset(sy);
            (sy < shell.h).then_some((shell.x + inset, shell.x + shell.w - inset))
        });
        let (mut lo, mut hi, mut solid_lo, mut solid_hi) = (f32::MAX, f32::MIN, f32::MIN, f32::MAX);
        for (l, r) in edges.iter().flatten() {
            (lo, hi, solid_lo, solid_hi) = (lo.min(*l), hi.max(*r), solid_lo.max(*l), solid_hi.min(*r));
        }
        let full = edges.iter().all(Option::is_some);
        let (x0, x1) = (lo.floor().max(0.0) as usize, (hi.ceil().max(0.0) as usize).min(width));
        if x0 >= x1 {
            continue;
        }
        let row = &mut canvas[y * width * 4..][..width * 4];
        for p in row[x0 * 4..x1 * 4].as_chunks_mut::<4>().0 {
            *p = body;
        }
        for s in sheets {
            blend_row(row, x0, x1, width, y, s);
        }
        let mut soften = |x: usize| {
            let (a, b) = (x as f32, x as f32 + 1.0);
            let cover: f32 = edges.iter().flatten().map(|(l, r)| (b.min(*r) - a.max(*l)).clamp(0.0, 1.0)).sum::<f32>() / SUB as f32;
            let k = (cover * 256.0) as u32;
            for c in &mut row[x * 4..x * 4 + 4] {
                *c = (u32::from(*c) * k / 256).min(255) as u8;
            }
        };
        if full && solid_lo < solid_hi {
            let (a, b) = ((solid_lo.ceil().max(0.0) as usize).clamp(x0, x1), (solid_hi.floor().max(0.0) as usize).clamp(x0, x1));
            (x0..a).chain(b.max(a)..x1).for_each(&mut soften);
        } else {
            (x0..x1).for_each(&mut soften);
        }
    }
}

fn blend_row(row: &mut [u8], x0: usize, x1: usize, width: usize, y: usize, s: &Sheet) {
    let k = (s.opacity.clamp(0.0, 1.0) * 256.0) as u32;
    let (sw, sh) = (s.pixmap.width() as usize, s.pixmap.height() as usize);
    if k == 0 || y >= sh {
        return;
    }
    let left = (width as isize - sw as isize) / 2;
    let from = (x0 as isize).max(left);
    let to = (x1 as isize).min(left + sw as isize);
    if from >= to {
        return;
    }
    let n = (to - from) as usize;
    let src = &s.pixmap.data()[(y * sw + (from - left) as usize) * 4..][..n * 4];
    let dst = &mut row[from as usize * 4..][..n * 4];
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
        if s[3] == 0 {
            continue;
        }
        let keep = 255 - u32::from(s[3]) * k / 256;
        for i in 0..4 {
            d[i] = (u32::from(s[i]) * k / 256 + (u32::from(d[i]) * keep + 127) / 255).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(c: &[u8], w: usize, x: usize, y: usize) -> u8 {
        c[(y * w + x) * 4 + 3]
    }

    #[test]
    fn the_shell_is_opaque_inside_soft_at_the_edge_and_clear_outside() {
        let (w, h) = (100, 60);
        let mut c = vec![0u8; w * h * 4];
        compose(&mut c, w, Shell { x: 20.0, w: 60.0, h: 40.0, radius: 12.0, ear: 6.0 }, [5, 5, 6, 255], &[]);
        assert_eq!(alpha(&c, w, 50, 20), 255);
        assert_eq!(alpha(&c, w, 20, 20), 255);
        assert_eq!(alpha(&c, w, 19, 20), 0);
        // Les congés débordent en haut, l'arrondi rentre en bas.
        assert!(alpha(&c, w, 17, 0) > 0 && alpha(&c, w, 17, 5) == 0);
        assert_eq!(alpha(&c, w, 20, 39), 0);
        assert!((24..29).any(|x| (1..255).contains(&alpha(&c, w, x, 37))));
        assert_eq!(alpha(&c, w, 50, 40), 0);
        // Symétrie.
        for y in 0..h {
            for x in 0..w {
                assert!(alpha(&c, w, x, y).abs_diff(alpha(&c, w, w - 1 - x, y)) <= 1, "{x},{y}");
            }
        }
    }

    #[test]
    fn sheets_are_centred_faded_and_clipped() {
        let mut sheet = Pixmap::new(80, 80).unwrap();
        sheet.fill(Color::WHITE);
        let (w, h) = (100, 60);
        let mut c = vec![0u8; w * h * 4];
        let shell = Shell { x: 40.0, w: 20.0, h: 20.0, radius: 0.0, ear: 0.0 };
        compose(&mut c, w, shell, [0, 0, 0, 255], &[Sheet { pixmap: &sheet, opacity: 0.5 }]);
        let p = (10 * w + 50) * 4;
        assert!((126..=129).contains(&c[p]) && c[p + 3] == 255);
        assert_eq!(alpha(&c, w, 30, 10), 0);
        assert_eq!(alpha(&c, w, 50, 30), 0);
    }
}
