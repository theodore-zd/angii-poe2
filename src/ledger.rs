use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Trade {
    pub spent: String,
    pub spent_amount: u32,
    pub received: String,
    pub received_amount: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleOrder {
    pub offered_amount: u32,
    pub trade: Trade,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub captured_at: i64,
    pub trade: Trade,
    pub offered_amount: Option<u32>,
}

impl Trade {
    pub fn rate(&self) -> Option<f64> {
        (self.spent_amount > 0 && self.received_amount > 0)
            .then(|| f64::from(self.received_amount) / f64::from(self.spent_amount))
    }
}

pub struct Ledger(Connection);

impl Ledger {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS trades (
                id INTEGER PRIMARY KEY,
                captured_at INTEGER NOT NULL,
                spent TEXT NOT NULL,
                spent_amount INTEGER NOT NULL,
                received TEXT NOT NULL,
                received_amount INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS trade_terms (
                trade_id INTEGER PRIMARY KEY REFERENCES trades(id),
                offered_amount INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS visible_orders (
                fingerprint TEXT PRIMARY KEY,
                spent_amounts TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS capture_status (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                message TEXT NOT NULL
            );",
        )?;
        Ok(Self(connection))
    }

    pub fn record(&mut self, orders: &[VisibleOrder], complete: bool, now: i64) -> Result<usize> {
        let mut visible = BTreeMap::new();
        for order in orders {
            let trade = &order.trade;
            let key = serde_json::to_string(&(
                &trade.spent,
                order.offered_amount,
                &trade.received,
                trade.received_amount,
            ))?;
            visible.entry(key).or_insert_with(Vec::new).push(order);
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut current = Vec::with_capacity(visible.len());
        let mut added = 0;
        for (fingerprint, trades) in visible {
            let previous = tx
                .query_row(
                    "SELECT spent_amounts FROM visible_orders WHERE fingerprint = ?",
                    [&fingerprint],
                    |row| row.get::<_, String>(0),
                )
                .optional()?;
            let previous: Vec<u32> = match previous {
                Some(json) => serde_json::from_str(&json)?,
                None => Vec::new(),
            };
            let count = trades.len();
            let mut unmatched = trades.clone();
            for spent in &previous {
                if let Some(index) = unmatched
                    .iter()
                    .position(|order| order.trade.spent_amount == *spent)
                {
                    unmatched.remove(index);
                }
            }
            let mut remembered = previous;
            for order in unmatched
                .into_iter()
                .take(count.saturating_sub(remembered.len()))
            {
                let trade = &order.trade;
                tx.execute(
                    "INSERT INTO trades (captured_at, spent, spent_amount, received, received_amount)
                     VALUES (?, ?, ?, ?, ?)",
                    params![now, trade.spent, trade.spent_amount, trade.received, trade.received_amount],
                )?;
                tx.execute(
                    "INSERT INTO trade_terms (trade_id, offered_amount) VALUES (?, ?)",
                    params![tx.last_insert_rowid(), order.offered_amount],
                )?;
                remembered.push(trade.spent_amount);
                added += 1;
            }
            let observed = if complete {
                trades
                    .iter()
                    .map(|order| order.trade.spent_amount)
                    .collect()
            } else {
                remembered
            };
            current.push((fingerprint, serde_json::to_string(&observed)?));
        }
        if complete {
            tx.execute("DELETE FROM visible_orders", [])?;
        }
        for (fingerprint, count) in current {
            tx.execute(
                "INSERT OR REPLACE INTO visible_orders (fingerprint, spent_amounts) VALUES (?, ?)",
                params![fingerprint, count],
            )?;
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn recent(&self) -> Result<Vec<Entry>> {
        self.history(250)
    }

    pub fn history(&self, limit: u32) -> Result<Vec<Entry>> {
        Ok(self
            .0
            .prepare(
                "SELECT trades.id, captured_at, spent, spent_amount, received, received_amount,
                        trade_terms.offered_amount
                 FROM trades LEFT JOIN trade_terms ON trade_terms.trade_id = trades.id
                 ORDER BY trades.id DESC LIMIT ?",
            )?
            .query_map([limit], |row| {
                Ok(Entry {
                    id: row.get(0)?,
                    captured_at: row.get(1)?,
                    trade: Trade {
                        spent: row.get(2)?,
                        spent_amount: row.get(3)?,
                        received: row.get(4)?,
                        received_amount: row.get(5)?,
                    },
                    offered_amount: row.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_status(&self, message: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO capture_status (id, message) VALUES (1, ?)",
            [message],
        )?;
        Ok(())
    }

    pub fn status(&self) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row(
                "SELECT message FROM capture_status WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?)
    }
}
