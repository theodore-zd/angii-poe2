mod layout;

use crate::{
    icons::Icons,
    ledger::{Trade, VisibleOrder},
};
use anyhow::{Context, Result};
use image::{RgbImage, imageops};
use layout::Layout;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::Model;
use rten_imageproc::RectF;
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum Scan {
    NotDetected,
    Exchange {
        listed: usize,
        completed: usize,
        unavailable: usize,
        unreadable: usize,
        complete: bool,
        trades: Vec<VisibleOrder>,
    },
}

pub struct ExchangeReader {
    ocr: OcrEngine,
    numbers: OcrEngine,
    icons: Icons,
}

impl ExchangeReader {
    pub fn open(cache: &Path) -> Result<Self> {
        let models = cache.join("models");
        let recognition = Model::load_file(models.join("text-recognition.onnx"))
            .context("Loading recognition model; run `angii setup` first")?;
        let ocr = OcrEngine::new(OcrEngineParams {
            recognition_model: Some(recognition),
            ..Default::default()
        })?;
        let numbers = OcrEngine::new(OcrEngineParams {
            recognition_model: Some(Model::load_file(models.join("text-recognition.onnx"))?),
            allowed_chars: Some("0123456789,/".into()),
            ..Default::default()
        })?;
        Ok(Self {
            ocr,
            numbers,
            icons: Icons::load(cache)?,
        })
    }

    pub fn read(&self, image: &RgbImage) -> Result<Scan> {
        let Some(layout) = layout::locate(image)? else {
            return Ok(Scan::NotDetected);
        };
        let expected = self.read_counter(image, &layout)?;
        let mut regions = Vec::new();
        for slot in 0..10 {
            let (x, y) = slot_origin(slot);
            regions.push(layout.region(x - 95., y - 11., 190., 23.));
        }
        let texts = read_regions(&self.ocr, image, &regions)?;
        let mut listed = 0;
        let mut completed = 0;
        let mut unavailable = 0;
        let mut uncertain = 0;
        let mut trades = Vec::new();
        for (slot, text) in texts.iter().enumerate() {
            match normalized(text).as_str() {
                "orderlisted" => listed += 1,
                "ordercompleted" | "ordercomplete" => {
                    completed += 1;
                    match self.read_card(image, &layout, slot)? {
                        Card::Trade(trade) => trades.push(trade),
                        Card::Unavailable => unavailable += 1,
                        Card::Uncertain => uncertain += 1,
                    }
                }
                _ => {}
            }
        }
        let complete = uncertain == 0
            && unavailable == 0
            && expected == Some(listed + completed)
            && layout.y + 840. * layout.scale <= image.height() as f32;
        if std::env::var_os("ANGII_DEBUG_SCAN").is_some() {
            eprintln!(
                "Order counter: {expected:?}; statuses: {texts:?}; uncertain cards: {uncertain}"
            );
        }
        Ok(Scan::Exchange {
            listed,
            completed,
            unavailable,
            unreadable: uncertain,
            complete,
            trades,
        })
    }

    fn read_counter(&self, image: &RgbImage, layout: &Layout) -> Result<Option<usize>> {
        let Some(crop) = crop(image, layout.region(342., 198., 42., 22.)) else {
            return Ok(None);
        };
        let mut contrast = imageops::grayscale(&crop);
        for pixel in contrast.pixels_mut() {
            pixel[0] = 255 - pixel[0].saturating_sub(37).saturating_mul(5);
        }
        let zero_shape = matching_edge_digits(&contrast);
        let contrast = imageops::resize(&contrast, 168, 88, imageops::FilterType::Triangle);
        let contrast = image::DynamicImage::ImageLuma8(contrast).into_rgb8();
        let region = [RectF::from_tlhw(0., 0., 88., 168.)];
        let texts = read_regions(&self.ocr, &contrast, &region)?;
        let count = order_count(&texts[0]);
        if std::env::var_os("ANGII_DEBUG_SCAN").is_some() {
            eprintln!("Counter OCR: {texts:?}; matching edge digits: {zero_shape}");
        }
        Ok(if zero_shape && count == Some(1) {
            Some(0)
        } else {
            count
        })
    }

    fn read_card(&self, image: &RgbImage, layout: &Layout, slot: usize) -> Result<Card> {
        let (x, y) = slot_origin(slot);
        let left = crop(image, layout.region(x - 161., y - 69., 54., 54.));
        let right = crop(image, layout.region(x + 107., y - 69., 54., 54.));
        let (Some(left), Some(right)) = (left, right) else {
            return Ok(Card::Uncertain);
        };
        if !has_color(&left) && !has_color(&right) {
            let league = read_regions(
                &self.ocr,
                image,
                &[layout.region(x - 100., y - 37., 200., 24.)],
            )?;
            let label = normalized(&league[0]);
            if ["earlyaccess", "standard", "hardcore", "ssf"]
                .iter()
                .any(|name| label.contains(name))
            {
                return Ok(Card::Unavailable);
            }
        }
        let texts = [
            (layout.region(x - 82., y - 67., 65., 21.), true),
            (layout.region(x + 16., y - 67., 65., 21.), true),
            (layout.region(x - 162., y - 68., 51., 17.), false),
        ]
        .into_iter()
        .map(|(region, trim)| self.read_amount(image, region, trim))
        .collect::<Result<Vec<_>>>()?;
        let leading = self.read_amount(image, layout.region(x + 107., y - 68., 15., 17.), false)?;
        let refund = if quantity(&leading) == Some(0) {
            Some(0)
        } else {
            quantity(&self.read_amount(image, layout.region(x + 107., y - 68., 51., 17.), false)?)
        };
        let mut quantities: Vec<_> = texts.iter().map(|text| quantity(text)).collect();
        if let Some(requested) = quantities[0]
            && requested >= 10
            && quantities[2].is_none_or(|observed| observed < 10_u32.pow(requested.ilog10()))
        {
            // A wide stack-count crop can include bright icon details to the right of the digits.
            let width = (5. + 11. * requested.to_string().len() as f32).min(51.);
            let stack =
                self.read_amount(image, layout.region(x - 162., y - 68., width, 17.), true)?;
            if std::env::var_os("ANGII_DEBUG_SCAN").is_some() {
                eprintln!("Order card {} narrower stack count: {stack:?}", slot + 1);
            }
            if quantity(&stack) == Some(requested) {
                quantities[2] = Some(requested);
            }
        }
        if std::env::var_os("ANGII_DEBUG_SCAN").is_some() {
            eprintln!(
                "Order card {} amounts: {texts:?}, refund {refund:?}",
                slot + 1
            );
        }
        let ([Some(requested), Some(offered), Some(received)], Some(refund)) =
            (quantities.as_slice(), refund)
        else {
            return Ok(Card::Uncertain);
        };
        let (Some(spent), Some(received_currency)) =
            (self.icons.identify(&right), self.icons.identify(&left))
        else {
            return Ok(Card::Uncertain);
        };
        Ok(completed_trade(
            spent,
            received_currency,
            *requested,
            *offered,
            *received,
            refund,
        )
        .map_or(Card::Uncertain, Card::Trade))
    }

    fn read_amount(&self, image: &RgbImage, region: RectF, trim: bool) -> Result<String> {
        let Some(crop) = crop(image, region) else {
            return Ok(String::new());
        };
        let digits = image::GrayImage::from_fn(crop.width(), crop.height(), |x, y| {
            let pixel = crop.get_pixel(x, y);
            let threshold = *pixel.0.iter().min().unwrap_or(&0);
            image::Luma([255 - threshold.saturating_sub(140).saturating_mul(5)])
        });
        let digits = if trim { trim_number(digits) } else { digits };
        let digits = imageops::resize(
            &digits,
            digits.width() * 3,
            digits.height() * 3,
            imageops::FilterType::Triangle,
        );
        let digits = image::DynamicImage::ImageLuma8(digits).into_rgb8();
        let bounds = RectF::from_tlhw(0., 0., digits.height() as f32, digits.width() as f32);
        let texts = read_regions(&self.numbers, &digits, &[bounds])?;
        Ok(texts.into_iter().next().unwrap_or_default())
    }
}

fn matching_edge_digits(image: &image::GrayImage) -> bool {
    let height = image.height();
    // AGENT: The slash descends between digits; use their upper band to separate glyphs.
    let spans: Vec<_> = (0..image.width() * 9 / 10)
        .filter(|&x| (height / 4..height * 3 / 5).any(|y| image.get_pixel(x, y)[0] < 128))
        .fold(Vec::<(u32, u32)>::new(), |mut spans, x| {
            match spans.last_mut() {
                Some((_, end)) if *end == x => *end += 1,
                _ => spans.push((x, x + 1)),
            }
            spans
        });
    let [first, _, _, last] = spans.as_slice() else {
        return false;
    };
    let digit = |&(left, right): &(u32, u32)| {
        let crop = imageops::crop_imm(image, left, 0, right - left, height).to_image();
        imageops::resize(&crop, 12, 20, imageops::FilterType::Triangle)
    };
    let first = digit(first);
    let last = digit(last);
    let distance: u32 = first
        .as_raw()
        .iter()
        .zip(last.as_raw())
        .map(|(&a, &b)| u32::from(a.abs_diff(b)))
        .sum();
    distance < 3_500
}

fn trim_number(digits: image::GrayImage) -> image::GrayImage {
    let columns = 0..digits.width();
    let contains_ink = |x| {
        (0..digits.height())
            .filter(|&y| digits.get_pixel(x, y)[0] < 100)
            .count()
            >= 2
    };
    let Some(first) = columns.clone().find(|&x| contains_ink(x)) else {
        return digits;
    };
    let last = columns.rev().find(|&x| contains_ink(x)).unwrap_or(first);
    let padding = digits.height() / 4;
    let left = first.saturating_sub(padding);
    let right = (last + padding + 1).min(digits.width());
    imageops::crop_imm(&digits, left, 0, right - left, digits.height()).to_image()
}

fn read_regions(ocr: &OcrEngine, image: &RgbImage, regions: &[RectF]) -> Result<Vec<String>> {
    let input = ocr.prepare_input(ImageSource::from_bytes(image.as_raw(), image.dimensions())?)?;
    let boxes: Vec<_> = regions
        .iter()
        .map(|rect| {
            vec![rten_imageproc::RotatedRect::new(
                rect.center(),
                rten_imageproc::Vec2::from_yx(-1., 0.),
                rect.width(),
                rect.height(),
            )]
        })
        .collect();
    Ok(ocr
        .recognize_text(&input, &boxes)?
        .into_iter()
        .map(|line| line.map(|line| line.to_string()).unwrap_or_default())
        .collect())
}

enum Card {
    Trade(VisibleOrder),
    Unavailable,
    Uncertain,
}

fn completed_trade(
    spent: String,
    received: String,
    request: u32,
    offer: u32,
    gained: u32,
    refund: u32,
) -> Option<VisibleOrder> {
    let cost = offer.checked_sub(refund)?;
    (request == gained && gained > 0 && cost > 0 && spent != received).then_some(VisibleOrder {
        offered_amount: offer,
        trade: Trade {
            spent,
            spent_amount: cost,
            received,
            received_amount: gained,
        },
    })
}

fn slot_origin(slot: usize) -> (f32, f32) {
    let x = if slot % 2 == 0 { -207. } else { 172. };
    (x, 350. + (slot / 2) as f32 * 120.)
}

fn normalized(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn quantity(text: &str) -> Option<u32> {
    let text = text.trim();
    let mut groups = text.split(',');
    let first = groups.next()?;
    if first.is_empty() || !first.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if groups.clone().next().is_some() && first.len() > 3 {
        return None;
    }
    if !groups.all(|group| group.len() == 3 && group.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    text.replace(',', "").parse().ok()
}

fn order_count(text: &str) -> Option<usize> {
    let text = text
        .trim()
        .replace(['S', 's'], "5")
        .replace(['O', 'o'], "0");
    let (count, limit) = text.split_once('/')?;
    let count = count.trim().parse::<usize>().ok()?;
    (limit.trim() == "10" && count <= 10).then_some(count)
}

fn crop(image: &RgbImage, rect: RectF) -> Option<RgbImage> {
    if rect.left() < 0.
        || rect.top() < 0.
        || rect.right() > image.width() as f32
        || rect.bottom() > image.height() as f32
    {
        return None;
    }
    Some(
        imageops::crop_imm(
            image,
            rect.left() as u32,
            rect.top() as u32,
            rect.width() as u32,
            rect.height() as u32,
        )
        .to_image(),
    )
}

fn has_color(image: &RgbImage) -> bool {
    image
        .pixels()
        .filter(|p| {
            let [r, g, b] = p.0;
            r.max(g).max(b) - r.min(g).min(b) > 20
        })
        .count()
        > (image.width() * image.height() / 20) as usize
}

#[cfg(test)]
mod tests {
    use super::completed_trade;

    #[test]
    fn full_fill_subtracts_returned_payment() {
        let order = completed_trade("Exalted Orb".into(), "Chaos Orb".into(), 2, 48, 2, 3)
            .expect("full fill with a refund");
        assert_eq!(order.offered_amount, 48);
        assert_eq!(order.trade.spent_amount, 45);
        assert_eq!(order.trade.received_amount, 2);
    }

    #[test]
    fn rejects_partial_or_impossible_fills() {
        assert!(completed_trade("Exalted Orb".into(), "Chaos Orb".into(), 2, 48, 1, 3).is_none());
        assert!(completed_trade("Exalted Orb".into(), "Chaos Orb".into(), 2, 48, 2, 49).is_none());
    }
}
