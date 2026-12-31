use angii::ledger::{Ledger, Trade, VisibleOrder};

#[test]
fn identical_orders_survive_restart_and_return_after_disappearance() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("trades.sqlite");
    let trade = VisibleOrder {
        offered_amount: 48,
        trade: Trade {
            spent: "Exalted Orb".into(),
            spent_amount: 45,
            received: "Chaos Orb".into(),
            received_amount: 2,
        },
    };
    let two = [trade.clone(), trade.clone()];
    let mut ledger = Ledger::open(&path)?;
    assert_eq!(ledger.record(&two, true, 100)?, 2);
    assert_eq!(ledger.record(&two, true, 110)?, 0);
    drop(ledger);

    let mut ledger = Ledger::open(&path)?;
    assert_eq!(ledger.record(&[], false, 120)?, 0);
    assert_eq!(ledger.record(&two, true, 130)?, 0);
    assert_eq!(
        ledger.record(&[trade.clone(), trade.clone(), trade.clone()], true, 140)?,
        1
    );
    assert_eq!(ledger.record(&[], true, 150)?, 0);
    assert_eq!(ledger.record(&[trade], true, 160)?, 1);
    let rows = ledger.recent()?;
    assert_eq!(
        rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        [4, 3, 2, 1]
    );
    assert_eq!(
        rows.iter().map(|row| row.captured_at).collect::<Vec<_>>(),
        [160, 140, 100, 100]
    );
    Ok(())
}

#[test]
fn claiming_a_refund_does_not_create_a_second_trade() -> anyhow::Result<()> {
    let mut ledger = Ledger::open("".as_ref())?;
    let mut order = VisibleOrder {
        offered_amount: 48,
        trade: Trade {
            spent: "Exalted Orb".into(),
            spent_amount: 45,
            received: "Chaos Orb".into(),
            received_amount: 2,
        },
    };
    assert_eq!(ledger.record(&[order.clone()], true, 100)?, 1);
    order.trade.spent_amount = 48;
    assert_eq!(ledger.record(&[order], true, 110)?, 0);
    assert_eq!(ledger.recent()?[0].trade.spent_amount, 45);
    Ok(())
}

#[test]
fn incomplete_scan_does_not_replace_the_saved_match() -> anyhow::Result<()> {
    let mut ledger = Ledger::open("".as_ref())?;
    let order = VisibleOrder {
        offered_amount: 48,
        trade: Trade {
            spent: "Exalted Orb".into(),
            spent_amount: 45,
            received: "Chaos Orb".into(),
            received_amount: 2,
        },
    };
    let mut other = order.clone();
    other.trade.spent_amount = 46;
    assert_eq!(ledger.record(std::slice::from_ref(&order), true, 100)?, 1);
    assert_eq!(ledger.record(std::slice::from_ref(&other), false, 110)?, 0);
    assert_eq!(ledger.record(&[order, other], true, 120)?, 1);
    assert_eq!(ledger.recent()?[0].trade.spent_amount, 46);
    Ok(())
}
#[test]
fn preserves_legacy_history_and_records_new_posted_terms() -> anyhow::Result<()> {
    use angii::ledger::{Ledger, Trade, VisibleOrder};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("trades.sqlite3");
    let db = rusqlite::Connection::open(&path)?;
    db.execute_batch(
        "CREATE TABLE trades (id INTEGER PRIMARY KEY, captured_at INTEGER NOT NULL,
          spent TEXT NOT NULL, spent_amount INTEGER NOT NULL, received TEXT NOT NULL,
          received_amount INTEGER NOT NULL);
         INSERT INTO trades VALUES (1, 10, 'Divine Orb', 1, 'Chaos Orb', 10);",
    )?;
    drop(db);

    let mut ledger = Ledger::open(&path)?;
    let order = VisibleOrder {
        offered_amount: 12,
        trade: Trade {
            spent: "Chaos Orb".into(),
            spent_amount: 10,
            received: "Divine Orb".into(),
            received_amount: 1,
        },
    };
    assert_eq!(ledger.record(std::slice::from_ref(&order), true, 20)?, 1);
    assert_eq!(ledger.record(&[order], true, 30)?, 0);
    drop(ledger);
    let rows = Ledger::open(&path)?.history(10)?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].offered_amount, Some(12));
    assert_eq!(rows[0].trade.rate(), Some(0.1));
    assert_eq!(rows[1].offered_amount, None);
    Ok(())
}
