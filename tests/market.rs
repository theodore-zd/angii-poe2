use angii::{ledger::Trade, market::MarketHour};

#[test]
fn compares_the_correct_pair_and_direction_separately_by_league() -> anyhow::Result<()> {
    let trade = Trade {
        spent: "Chaos Orb".into(),
        spent_amount: 3,
        received: "Divine Orb".into(),
        received_amount: 2,
    };
    let digest = MarketHour::parse(3600, br#"{
        "next_change_id":7200,
        "markets":[
          {"league":"Standard","market_pair":["Metadata/Items/Currency/CurrencyModValues","Metadata/Items/Currency/CurrencyRerollRare"],
           "volume_traded":{"Metadata/Items/Currency/CurrencyModValues":10,"Metadata/Items/Currency/CurrencyRerollRare":20}},
          {"league":"HC Early Access","market_pair":["Metadata/Items/Currency/CurrencyRerollRare","Metadata/Items/Currency/CurrencyModValues"],
           "volume_traded":{"Metadata/Items/Currency/CurrencyRerollRare":10,"Metadata/Items/Currency/CurrencyModValues":10}}
        ]}"#)?;
    let quotes = digest.compare(&trade)?;
    assert_eq!(quotes.len(), 2);
    assert_eq!(quotes[0].league, "HC Early Access");
    assert_eq!(quotes[0].rate, 1.0);
    assert_eq!(quotes[1].league, "Standard");
    assert_eq!(quotes[1].rate, 0.5);
    assert!((quotes[1].difference_percent - 100. / 3.).abs() < 1e-8);
    assert!(MarketHour::parse(7200, br#"{"next_change_id":7200,"markets":[]}"#).is_err());
    Ok(())
}
