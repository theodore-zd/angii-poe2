use anyhow::Result;
use image::{GrayImage, RgbImage, imageops};
use rten_imageproc::RectF;

const TITLE: &[u8] = include_bytes!("../../assets/exchange-title.png");

pub(super) struct Layout {
    pub y: f32,
    pub scale: f32,
    x: f32,
}

impl Layout {
    pub fn region(&self, x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF::from_tlhw(
            self.y + y * self.scale,
            self.x + x * self.scale,
            h * self.scale,
            w * self.scale,
        )
    }
}

pub(super) fn locate(image: &RgbImage) -> Result<Option<Layout>> {
    let title = image::load_from_memory(TITLE)?.into_luma8();
    let search = imageops::crop_imm(image, 0, 0, image.width(), image.height() / 3).to_image();
    let search = imageops::grayscale(&search);
    let coarse = imageops::resize(
        &search,
        (search.width() / 4).max(1),
        (search.height() / 4).max(1),
        imageops::FilterType::Triangle,
    );
    let base = image.height() as f32 / 1440.;
    let mut best = None;
    for multiplier in [1., 0.9, 1.1, 0.8, 1.2] {
        let scale = base * multiplier;
        let candidate = resize(&title, scale / 4.);
        let Some((x, y, _)) = find(&coarse, &candidate, 0, 0, coarse.width(), coarse.height())
        else {
            continue;
        };
        let x = x * 4;
        let y = y * 4;
        let candidate = resize(&title, scale);
        if let Some((x, y, score)) = find(
            &search,
            &candidate,
            x.saturating_sub(6),
            y.saturating_sub(6),
            x + 6,
            y + 6,
        ) && best.is_none_or(|(_, _, _, previous)| score < previous)
        {
            best = Some((x, y, scale, score));
        }
    }
    let Some((x, y, scale, score)) = best else {
        return Ok(None);
    };
    let candidate = resize(&title, scale);
    Ok((score < 44.).then_some(Layout {
        x: x as f32 + candidate.width() as f32 / 2.,
        y: y as f32 + candidate.height() as f32 / 2.,
        scale: scale * 1.28,
    }))
}

fn resize(image: &GrayImage, scale: f32) -> GrayImage {
    imageops::resize(
        image,
        (image.width() as f32 * scale).round().max(1.) as u32,
        (image.height() as f32 * scale).round().max(1.) as u32,
        imageops::FilterType::Triangle,
    )
}

fn find(
    image: &GrayImage,
    template: &GrayImage,
    x_min: u32,
    y_min: u32,
    x_max: u32,
    y_max: u32,
) -> Option<(u32, u32, f32)> {
    let x_max = x_max.min(image.width().checked_sub(template.width())?);
    let y_max = y_max.min(image.height().checked_sub(template.height())?);
    // AGENT: Weight the title lettering rather than matching the largely dark background.
    let samples: Vec<_> = template
        .enumerate_pixels()
        .filter(|(x, y, value)| (x + y) % 3 == 0 && value[0] > 95)
        .map(|(x, y, value)| (x, y, value[0]))
        .collect();
    if samples.is_empty() {
        return None;
    }
    let mut best = None;
    let mut best_error = u32::MAX;
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            let mut error = 0;
            for &(tx, ty, value) in &samples {
                error += u32::from(value.abs_diff(image.get_pixel(x + tx, y + ty)[0]));
                if error >= best_error {
                    break;
                }
            }
            if error < best_error {
                best_error = error;
                best = Some((x, y, error as f32 / samples.len() as f32));
            }
        }
    }
    best
}
