//! Texte : une seule famille chargée au départ. Une police de secours n'est cherchée
//! (par fontconfig) que lorsqu'un caractère manque : parcourir toutes les polices du
//! système coûterait plus de mémoire que tout le reste du programme.

use cosmic_text::{Attrs, Buffer, Ellipsize, EllipsizeHeightLimit, Family, FeatureTag, FontFeatures, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap, fontdb};
use std::collections::HashSet;
use std::process::Command;
use tiny_skia::PixmapMut;

const DEFAULT_FAMILY: &str = "Ubuntu Sans";

pub struct Text {
    fonts: FontSystem,
    cache: SwashCache,
    family: String,
    loaded: HashSet<String>,
    /// Caractères déjà cherchés, trouvés ou non.
    asked: HashSet<char>,
}

pub struct Line {
    buffer: Buffer,
    pub width: f32,
}

/// Fichier de police proposé par fontconfig pour ce motif.
fn fc_match(pattern: &str) -> Option<String> {
    let out = Command::new("fc-match").args(["-f", "%{file}", "--", pattern]).output().ok()?;
    let file = String::from_utf8(out.stdout).ok()?;
    (out.status.success() && !file.is_empty()).then_some(file)
}

impl Text {
    pub fn new(family: &str) -> Self {
        let wanted = if family.is_empty() { DEFAULT_FAMILY } else { family };
        let mut db = fontdb::Database::new();
        let mut loaded = HashSet::new();
        if let Some(file) = fc_match(wanted) {
            let _ = db.load_font_file(&file);
            loaded.insert(file);
        }
        // La famille réelle du fichier : fontconfig a pu en choisir une autre.
        let family = db.faces().next().and_then(|f| f.families.first()).map_or_else(|| wanted.to_string(), |f| f.0.clone());
        let fonts = FontSystem::new_with_locale_and_db("fr".into(), db);
        Self { fonts, cache: SwashCache::new(), family, loaded, asked: HashSet::new() }
    }

    /// Met en forme une ligne, coupée par « … » au-delà de `max` pixels.
    pub fn line(&mut self, s: &str, size: f32, weight: u16, max: f32) -> Line {
        let line = self.shape(s, size, weight, max);
        if self.load_missing(&line, s) { self.shape(s, size, weight, max) } else { line }
    }

    fn shape(&mut self, s: &str, size: f32, weight: u16, max: f32) -> Line {
        let mut features = FontFeatures::new();
        features.enable(FeatureTag::new(b"tnum"));
        let attrs = Attrs::new().family(Family::Name(&self.family)).weight(Weight(weight)).font_features(features);
        let mut buffer = Buffer::new_empty(Metrics::new(size, size * 1.3));
        buffer.set_wrap(Wrap::None);
        buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        buffer.set_size(Some(max.max(1.0)), None);
        buffer.set_text(s, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let width = buffer.layout_runs().next().map_or(0.0, |r| r.line_w);
        Line { buffer, width }
    }

    /// Charge une police pour les caractères sans glyphe. Vrai si quelque chose a été ajouté.
    fn load_missing(&mut self, line: &Line, s: &str) -> bool {
        let mut missing: Vec<char> = Vec::new();
        for run in line.buffer.layout_runs() {
            for g in run.glyphs.iter().filter(|g| g.glyph_id == 0) {
                missing.extend(s.get(g.start..g.end).unwrap_or_default().chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
        }
        let mut added = false;
        // Quelques recherches au plus par ligne : un titre exotique ne doit pas bloquer l'affichage.
        for c in missing.into_iter().take(4) {
            if self.asked.insert(c)
                && let Some(file) = fc_match(&format!("sans:charset={:x}", c as u32))
                && self.loaded.insert(file.clone())
            {
                added |= self.fonts.db_mut().load_font_file(&file).is_ok();
            }
        }
        added
    }

    /// Dessine la ligne, centrée verticalement sur `cy` d'après la hauteur des capitales.
    pub fn draw(&mut self, line: &Line, target: &mut PixmapMut, x: f32, cy: f32, color: [u8; 4]) {
        let size = line.buffer.metrics().font_size;
        let baseline = (cy + size * 0.35).round();
        let (w, h) = (target.width() as i32, target.height() as i32);
        let data = target.data_mut();
        for run in line.buffer.layout_runs() {
            for g in run.glyphs {
                let p = g.physical((x, baseline), 1.0);
                let Some(img) = self.cache.get_image(&mut self.fonts, p.cache_key) else { continue };
                let (left, top) = (p.x + img.placement.left, p.y - img.placement.top);
                let (iw, ih) = (img.placement.width as i32, img.placement.height as i32);
                for row in 0..ih {
                    for col in 0..iw {
                        let (px, py) = (left + col, top + row);
                        if px < 0 || py < 0 || px >= w || py >= h {
                            continue;
                        }
                        let i = (row * iw + col) as usize;
                        let (rgb, a) = match img.content {
                            SwashContent::Mask => (color, u32::from(img.data[i]) * u32::from(color[3]) / 255),
                            _ => {
                                let c = &img.data[i * 4..i * 4 + 4];
                                ([c[0], c[1], c[2], 255], u32::from(c[3]) * u32::from(color[3]) / 255)
                            }
                        };
                        if a > 0 {
                            over(&mut data[((py * w + px) * 4) as usize..][..4], rgb, a);
                        }
                    }
                }
            }
        }
    }

    /// Oublie les glyphes gardés quand il y en a trop (titres variés sur des semaines).
    pub fn trim(&mut self) {
        if self.cache.image_cache.len() > 600 {
            self.cache = SwashCache::new();
        }
    }
}

/// Pose une couleur non prémultipliée d'opacité `a` sur un pixel prémultiplié.
fn over(dst: &mut [u8], [r, g, b, _]: [u8; 4], a: u32) {
    let mix = |s: u8, d: u8| ((u32::from(s) * a + u32::from(d) * (255 - a) + 127) / 255) as u8;
    dst[0] = mix(r, dst[0]);
    dst[1] = mix(g, dst[1]);
    dst[2] = mix(b, dst[2]);
    dst[3] = mix(255, dst[3]);
}
