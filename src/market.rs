use crate::ledger::Trade;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, process::Command};

const HOUR: i64 = 3600;

#[derive(Deserialize)]
pub struct MarketHour {
    next_change_id: i64,
    markets: Vec<Market>,
}

#[derive(Deserialize)]
struct Market {
    league: String,
    market_pair: [String; 2],
    volume_traded: BTreeMap<String, u64>,
}

pub struct MarketComparison {
    pub league: String,
    pub rate: f64,
    pub difference_percent: f64,
    pub spent_volume: u64,
}

pub fn previous_hour(captured_at: i64) -> i64 {
    captured_at
        .saturating_sub(captured_at.rem_euclid(HOUR))
        .saturating_sub(HOUR)
}

impl MarketHour {
    pub fn parse(hour: i64, body: &[u8]) -> Result<Self> {
        let data: Self = serde_json::from_slice(body).context("Invalid PoE2 market response")?;
        ensure!(
            hour.checked_add(HOUR) == Some(data.next_change_id),
            "The market feed didn't return the requested hour"
        );
        Ok(data)
    }

    pub fn fetch(hour: i64) -> Result<Self> {
        ensure!(hour >= 0 && hour % HOUR == 0, "Invalid market hour");
        let url = format!("https://web.poecdn.com/api/currency-exchange/poe2/{hour}");
        let output = Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--compressed",
                "--max-time",
                "15",
                "--max-filesize",
                "16000000",
                "--user-agent",
                concat!("Angii/", env!("CARGO_PKG_VERSION")),
                &url,
            ])
            .output()
            .context("Could not run curl")?;
        ensure!(
            output.status.success(),
            "Could not load PoE2 market data: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        Self::parse(hour, &output.stdout)
    }

    pub fn supports(trade: &Trade) -> bool {
        item_id(&trade.spent).is_some()
            && item_id(&trade.received).is_some()
            && trade.rate().is_some()
    }

    pub fn compare(&self, trade: &Trade) -> Result<Vec<MarketComparison>> {
        let spent = item_id(&trade.spent).context("Spent currency has no verified market ID")?;
        let received =
            item_id(&trade.received).context("Received currency has no verified market ID")?;
        let actual = trade.rate().context("Trade has no valid exchange rate")?;
        let mut quotes: Vec<_> = self
            .markets
            .iter()
            .filter_map(|market| {
                let [first, second] = &market.market_pair;
                if !((first == spent && second == received)
                    || (first == received && second == spent))
                {
                    return None;
                }
                let spent_volume = *market.volume_traded.get(spent)?;
                let received_volume = *market.volume_traded.get(received)?;
                if spent_volume == 0 || received_volume == 0 {
                    return None;
                }
                let rate = received_volume as f64 / spent_volume as f64;
                Some(MarketComparison {
                    league: market.league.clone(),
                    rate,
                    difference_percent: (actual / rate - 1.) * 100.,
                    spent_volume,
                })
            })
            .collect();
        quotes.sort_by(|a, b| a.league.cmp(&b.league));
        Ok(quotes)
    }
}

// Market IDs are base item IDs, distinct from the icons and trade-site slugs.
fn item_id(name: &str) -> Option<&'static str> {
    Some(match name {
        "Chaos Orb" => "Metadata/Items/Currency/CurrencyRerollRare",
        "Greater Chaos Orb" => "Metadata/Items/Currency/CurrencyRerollRare2",
        "Perfect Chaos Orb" => "Metadata/Items/Currency/CurrencyRerollRare3",
        "Exalted Orb" => "Metadata/Items/Currency/CurrencyAddModToRare",
        "Greater Exalted Orb" => "Metadata/Items/Currency/CurrencyAddModToRare2",
        "Perfect Exalted Orb" => "Metadata/Items/Currency/CurrencyAddModToRare3",
        "Divine Orb" => "Metadata/Items/Currency/CurrencyModValues",
        "Adept Rune" => "Metadata/Items/SoulCores/RuneDexterity",
        "Glacial Rune" => "Metadata/Items/SoulCores/RuneCold",
        "Resolve Rune" => "Metadata/Items/SoulCores/RuneIntelligence",
        "Soul Core of Jiquani" => "Metadata/Items/SoulCores/SoulCoreMaxLife",
        _ => return None,
    })
}
