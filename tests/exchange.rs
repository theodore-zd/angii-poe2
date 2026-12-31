use angii::{
    exchange::{ExchangeReader, Scan},
    ledger::{Ledger, Trade, VisibleOrder},
};
use std::path::Path;

#[test]
#[ignore = "requires the local OCR models and icon catalog; run after angii setup"]
fn completed_soul_core_order_reads_both_digits_and_both_icons() -> anyhow::Result<()> {
    let reader = ExchangeReader::open(&angii::paths::cache_dir()?)?;
    let image = image::open("tests/fixtures/exchange/completed-chaos.png")?.into_rgb8();
    let Scan::Exchange {
        trades,
        completed: 3,
        unavailable: 2,
        unreadable: 0,
        complete,
        ..
    } = reader.read(&image)?
    else {
        panic!("Expected three completed orders, including two from another league");
    };
    assert_eq!(
        trades,
        [VisibleOrder {
            offered_amount: 2,
            trade: Trade {
                spent: "Soul Core of Jiquani".into(),
                spent_amount: 2,
                received: "Chaos Orb".into(),
                received_amount: 43,
            },
        }]
    );
    let folder = tempfile::tempdir()?;
    let mut ledger = Ledger::open(&folder.path().join("trades.sqlite3"))?;
    let scan = || Scan::Exchange {
        listed: 2,
        completed: 3,
        unavailable: 2,
        unreadable: 0,
        complete,
        trades: trades.clone(),
    };
    assert_eq!(
        angii::capture::record_scan(&mut ledger, scan(), 100, "XCap", true)?,
        "Saved 1 · 2 other-league skipped · XCap"
    );
    assert_eq!(
        angii::capture::record_scan(&mut ledger, scan(), 110, "XCap", true)?,
        "Saved 0 · 1 already saved · 2 other-league skipped · XCap"
    );
    assert_eq!(ledger.recent()?.len(), 1);
    Ok(())
}

#[test]
#[ignore = "requires the local OCR models and rune icons; run after angii setup"]
fn completed_rune_orders_are_saved_once() -> anyhow::Result<()> {
    let reader = ExchangeReader::open(&angii::paths::cache_dir()?)?;
    let image = image::open("tests/fixtures/exchange/completed-runes.png")?.into_rgb8();
    let scan = reader.read(&image)?;
    let Scan::Exchange {
        trades,
        complete,
        unavailable: 2,
        unreadable: 0,
        ..
    } = scan
    else {
        panic!("Expected exactly two unavailable cards and no unreadable cards, found {scan:?}");
    };
    let mut ledger = Ledger::open("".as_ref())?;
    assert_eq!(ledger.record(&trades, complete, 100)?, 3, "{trades:?}");
    assert_eq!(ledger.record(&trades, complete, 110)?, 0);
    let mut saved: Vec<_> = ledger
        .recent()?
        .into_iter()
        .map(|entry| entry.trade)
        .collect();
    saved.sort_by_key(|trade| trade.received_amount);
    for (trade, (rune, amount)) in
        saved
            .iter()
            .zip([("Glacial Rune", 7), ("Adept Rune", 9), ("Resolve Rune", 17)])
    {
        assert_eq!(trade.spent, rune);
        assert_eq!(trade.spent_amount, 1);
        assert_eq!(trade.received, "Exalted Orb");
        assert_eq!(trade.received_amount, amount);
    }
    Ok(())
}

#[test]
#[ignore = "requires the local OCR models; run after angii setup"]
fn original_references_agree_when_the_panel_moves() -> anyhow::Result<()> {
    let cache = angii::paths::cache_dir()?;
    let reader = ExchangeReader::open(&cache)?;
    for fixture in [
        "both-side-panels",
        "skills-open",
        "inventory-open",
        "exchange-only",
    ] {
        let image =
            image::open(Path::new("tests/fixtures/exchange").join(format!("{fixture}.png")))?;
        let scan = reader.read(&image.to_rgb8())?;
        assert_eq!(
            scan,
            Scan::Exchange {
                listed: 3,
                completed: 2,
                unavailable: 2,
                unreadable: 0,
                complete: false,
                trades: vec![]
            },
            "{fixture}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires the local OCR models and icon catalog; run after angii setup"]
fn claimable_card_extracts_the_actual_exchange() -> anyhow::Result<()> {
    let cache = angii::paths::cache_dir()?;
    let reader = ExchangeReader::open(&cache)?;
    let mut image = image::open("tests/fixtures/exchange/both-side-panels.png")?.into_rgb8();
    let card = image::open("tests/fixtures/exchange/claimable-card.png")?.into_rgb8();
    let card = image::imageops::resize(&card, 515, 202, image::imageops::FilterType::Lanczos3);
    let card = image::imageops::crop_imm(&card, 0, 31, 515, 139).to_image();
    image::imageops::replace(&mut image, &card, 770, 495);
    image::imageops::replace(&mut image, &card, 770, 649);
    let Scan::Exchange {
        trades, complete, ..
    } = reader.read(&image)?
    else {
        panic!("Exchange panel not found");
    };
    assert!(!complete);
    let expected = VisibleOrder {
        offered_amount: 1,
        trade: Trade {
            spent: "Exalted Orb".into(),
            spent_amount: 1,
            received: "Greater Jeweller's Orb".into(),
            received_amount: 2,
        },
    };
    assert_eq!(trades, [expected.clone(), expected]);
    let mut ledger = Ledger::open("".as_ref())?;
    assert_eq!(ledger.record(&trades, complete, 100)?, 2);
    assert_eq!(ledger.record(&trades, complete, 110)?, 0);
    Ok(())
}

#[test]
#[ignore = "requires the local OCR model; run after angii setup"]
fn a_non_exchange_window_is_not_a_cleared_order_list() -> anyhow::Result<()> {
    let reader = ExchangeReader::open(&angii::paths::cache_dir()?)?;
    let image = image::RgbImage::new(1280, 720);
    assert_eq!(reader.read(&image)?, Scan::NotDetected);
    Ok(())
}

#[test]
#[ignore = "requires the local OCR model; run after angii setup"]
fn verified_empty_panel_can_retire_previous_orders() -> anyhow::Result<()> {
    let reader = ExchangeReader::open(&angii::paths::cache_dir()?)?;
    let mut image = image::open("tests/fixtures/exchange/both-side-panels.png")?.into_rgb8();
    let blank = image::RgbImage::from_pixel(990, 635, image::Rgb([45, 45, 44]));
    image::imageops::replace(&mut image, &blank, 780, 490);
    let counter = image::open("tests/fixtures/exchange/empty-counter.png")?.into_rgb8();
    image::imageops::replace(&mut image, &counter, 1717, 428);
    assert_eq!(
        reader.read(&image)?,
        Scan::Exchange {
            listed: 0,
            completed: 0,
            unavailable: 0,
            unreadable: 0,
            complete: true,
            trades: vec![],
        },
    );
    Ok(())
}
