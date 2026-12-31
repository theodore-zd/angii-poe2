use anyhow::{Context, Result};
use image::{GrayImage, RgbImage, RgbaImage, imageops};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
pub struct IconSource {
    pub file: String,
    pub text: String,
}

#[derive(Deserialize)]
pub(crate) struct SocketableCatalog {
    result: Vec<RuneGroup>,
}

#[derive(Deserialize)]
struct RuneGroup {
    id: String,
    entries: Vec<RuneSource>,
}

#[derive(Deserialize)]
pub(crate) struct RuneSource {
    pub id: String,
    pub text: String,
    pub image: Option<String>,
}

impl SocketableCatalog {
    pub(crate) fn load(dir: &Path) -> Result<Vec<RuneSource>> {
        let path = dir.join("catalog.json");
        if !path.exists() {
            return Ok(Vec::new());
        }
        let catalog: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        let entries = catalog
            .result
            .into_iter()
            .filter(|group| group.id == "Runes" || group.id == "Vaal")
            .flat_map(|group| group.entries);
        Ok(entries
            .filter(|rune| {
                (rune.id.ends_with("-rune") || rune.id.starts_with("soul-core-of-"))
                    && rune
                        .id
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
            .collect())
    }
}

pub struct Icons {
    items: Vec<(String, Vec<RgbaImage>)>,
    runes: Vec<(String, Vec<GrayImage>)>,
    soul_cores: Vec<(String, Vec<GrayImage>)>,
}

impl Icons {
    pub fn load(cache: &Path) -> Result<Self> {
        let dir = cache.join("icons");
        let manifest = dir.join("manifest.json");
        let sources: Vec<IconSource> = if manifest.exists() {
            serde_json::from_slice(&std::fs::read(manifest)?)?
        } else {
            Vec::new()
        };
        let mut entries = Vec::new();
        for source in sources {
            let path = dir.join(&source.file);
            if !path.is_file() {
                continue;
            }
            let sprite = image::open(&path)
                .with_context(|| format!("Reading icon {}", path.display()))?
                .to_rgba8();
            entries.push((source.text, templates(&sprite)));
        }
        let rune_dir = cache.join("runes");
        let mut runes = Vec::new();
        let mut soul_cores = Vec::new();
        for rune in SocketableCatalog::load(&rune_dir)? {
            let path = rune_dir.join(format!("{}.png", rune.id));
            if !path.is_file() {
                continue;
            }
            let sprite = image::open(&path)?.into_rgba8();
            let entries = if rune.id.starts_with("soul-core-of-") {
                &mut soul_cores
            } else {
                &mut runes
            };
            entries.push((rune.text, socketable_templates(&sprite)));
        }
        Ok(Self {
            items: entries,
            runes,
            soul_cores,
        })
    }

    pub fn identify(&self, crop: &RgbImage) -> Option<String> {
        let crop = imageops::resize(crop, 48, 48, imageops::FilterType::Triangle);
        let grayscale = crop
            .pixels()
            .filter(|pixel| {
                let [r, g, b] = pixel.0;
                r.max(g).max(b) - r.min(g).min(b) > 18
            })
            .count()
            < 110;
        self.identify_item(&crop, grayscale)
            .or_else(|| identify_socketable(&crop, &self.runes, false))
            .or_else(|| identify_socketable(&crop, &self.soul_cores, true))
    }

    fn identify_item(&self, crop: &RgbImage, grayscale: bool) -> Option<String> {
        let mut matches: Vec<_> = self
            .items
            .iter()
            .map(|(name, sprites)| {
                let score = sprites
                    .iter()
                    .map(|sprite| distance(sprite, crop, grayscale))
                    .fold(f32::INFINITY, f32::min);
                (score, name)
            })
            .collect();
        matches.sort_by(|a, b| a.0.total_cmp(&b.0));
        let &(score, name) = matches.first()?;
        if std::env::var_os("ANGII_DEBUG_SCAN").is_some() {
            eprintln!("Closest icons: {:?}", &matches[..matches.len().min(4)]);
        }
        if score >= 0.28 {
            return None;
        }
        let close: Vec<_> = matches.iter().take_while(|m| m.0 - score < 0.015).collect();
        if close.len() == 1 {
            return Some(name.clone());
        }
        if !close
            .iter()
            .all(|(_, candidate)| family(candidate) == family(name))
        {
            return None;
        }
        let tier = tier_marker(crop);
        close
            .into_iter()
            .find(|(_, name)| {
                let name_tier = if name.starts_with("Perfect ") {
                    3
                } else if name.starts_with("Greater ") {
                    2
                } else {
                    1
                };
                name_tier == tier
            })
            .map(|(_, name)| (*name).clone())
    }
}

fn identify_socketable(
    crop: &RgbImage,
    entries: &[(String, Vec<GrayImage>)],
    soul_core: bool,
) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let crop = imageops::grayscale(crop);
    let sample = |bounds: std::ops::Range<u32>, detail: bool| {
        let pixels: Vec<_> = bounds
            .clone()
            .flat_map(|y| bounds.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| {
                if soul_core {
                    x >= 20 || y >= 15
                } else {
                    x >= 17 || y >= 14
                }
            })
            .filter(|&(x, y)| !detail || (x < 24 && y < 27))
            .collect();
        let mean = pixels
            .iter()
            .map(|&(x, y)| f32::from(crop.get_pixel(x, y)[0]))
            .sum::<f32>()
            / pixels.len() as f32;
        let samples: Vec<_> = pixels
            .iter()
            .map(|&(x, y)| (x, y, f32::from(crop.get_pixel(x, y)[0]) - mean))
            .collect();
        let energy = samples
            .iter()
            .map(|&(_, _, value)| value * value)
            .sum::<f32>();
        (samples, energy)
    };
    let (samples, energy) = sample(if soul_core { 3..45 } else { 9..39 }, false);
    // Soul Cores share a bottle silhouette. Require the distinct effect near its neck
    // to agree with the whole-icon match at the same alignment.
    let detail = soul_core.then(|| sample(3..45, true));
    let step = if soul_core { 1 } else { 2 };
    let mut matches: Vec<_> = entries
        .iter()
        .map(|(name, templates)| {
            let mut best = 0_f32;
            let mut best_detail = 0_f32;
            for template in templates {
                for dy in (0..=8).step_by(step) {
                    for dx in (0..=8).step_by(step) {
                        let score = icon_similarity(template, &samples, energy, dx, dy);
                        if score > best {
                            best = score;
                            best_detail = detail.as_ref().map_or(0., |(samples, energy)| {
                                icon_similarity(template, samples, *energy, dx, dy)
                            });
                        }
                    }
                }
            }
            (best, best_detail, name)
        })
        .collect();
    matches.sort_by(|a, b| b.0.total_cmp(&a.0));
    if std::env::var_os("ANGII_DEBUG_SCAN").is_some() {
        eprintln!(
            "Closest grayscale socketables: {:?}",
            &matches[..matches.len().min(4)]
        );
    }
    let &(score, detail_score, name) = matches.first()?;
    let second = matches.get(1).map_or(0., |entry| entry.0);
    let confident = if soul_core {
        let other_detail = matches
            .iter()
            .skip(1)
            .map(|entry| entry.1)
            .fold(0., f32::max);
        score >= 0.84
            && score - second >= 0.012
            && detail_score >= 0.73
            && detail_score - other_detail >= 0.045
    } else {
        score >= 0.8 && score - second >= 0.08
    };
    confident.then(|| name.clone())
}

fn socketable_templates(sprite: &RgbaImage) -> Vec<GrayImage> {
    let shade = imageops::grayscale(sprite);
    let silhouette = GrayImage::from_fn(sprite.width(), sprite.height(), |x, y| {
        let alpha = u16::from(sprite.get_pixel(x, y)[3]);
        image::Luma([(u16::from(shade.get_pixel(x, y)[0]) * alpha / 255) as u8])
    });
    [38, 42, 46, 50, 52]
        .into_iter()
        .map(|size| {
            let scaled = imageops::resize(&silhouette, size, size, imageops::FilterType::Triangle);
            let mut frame = GrayImage::new(56, 56);
            let offset = i64::from((56 - size) / 2);
            imageops::replace(&mut frame, &scaled, offset, offset);
            frame
        })
        .collect()
}

fn icon_similarity(
    template: &GrayImage,
    samples: &[(u32, u32, f32)],
    energy: f32,
    dx: u32,
    dy: u32,
) -> f32 {
    let (mut sum, mut squared, mut overlap) = (0., 0., 0.);
    for &(x, y, observed) in samples {
        let value = f32::from(template.get_pixel(x + dx, y + dy)[0]);
        sum += value;
        squared += value * value;
        overlap += value * observed;
    }
    let variance = squared - sum * sum / samples.len() as f32;
    overlap / (energy * variance).sqrt().max(1.)
}

fn family(name: &str) -> &str {
    ["Greater ", "Perfect ", "Lesser "]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(name)
}

fn tier_marker(crop: &RgbImage) -> usize {
    let mut strokes = 0;
    let mut previous = false;
    for x in 30..46 {
        let bright = (31..46)
            .filter(|&y| crop.get_pixel(x, y).0.iter().all(|v| *v > 195))
            .count()
            >= 5;
        if bright && !previous {
            strokes += 1;
        }
        previous = bright;
    }
    strokes.max(1)
}

fn templates(sprite: &RgbaImage) -> Vec<RgbaImage> {
    // AGENT: Game slots center the original sprite; the CDN art may have transparent padding.
    [38, 43, 48]
        .into_iter()
        .map(|size| {
            let scaled = imageops::thumbnail(sprite, size, size);
            let mut frame = RgbaImage::new(48, 48);
            let x = i64::from((48 - scaled.width()) / 2);
            let y = i64::from((48 - scaled.height()) / 2);
            imageops::replace(&mut frame, &scaled, x, y);
            frame
        })
        .collect()
}

fn distance(sprite: &RgbaImage, crop: &RgbImage, grayscale: bool) -> f32 {
    let mut total = 0_u32;
    let mut seen = 0;
    let background = crop.get_pixel(2, 44).0;
    for (x, y, pixel) in sprite.enumerate_pixels() {
        if (x < 21 && y < 13) || x < 2 || y < 2 || x > 45 || y > 45 {
            continue;
        }
        let observed = crop.get_pixel(x, y);
        let alpha = u32::from(pixel.0[3]);
        let blend = |value: u8, base: u8| {
            ((u32::from(value) * alpha + u32::from(base) * (255 - alpha)) / 255) as u8
        };
        if grayscale {
            let [r, g, b, _] = pixel.0;
            let gray =
                (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) as u8;
            total += u32::from(blend(gray, background[1]).abs_diff(observed.0[1])) * 3;
        } else {
            total += (0..3)
                .map(|i| u32::from(blend(pixel.0[i], background[i]).abs_diff(observed.0[i])))
                .sum::<u32>();
        }
        seen += 3;
    }
    total as f32 / (seen as f32 * 255.)
}
