//! The points of the graphs in `state.db`: every five seconds for an hour, every
//! minute for a day, every ten minutes for a week. What is older goes away with
//! each writing, so the file stays as large as a week needs.

use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "
CREATE TABLE series (
  id  INTEGER PRIMARY KEY,
  key TEXT NOT NULL UNIQUE          -- 'computer', 'term:<ID>', 'chat:<ID of its Claude session>'
);
CREATE TABLE sample (
  series   INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
  tier     INTEGER NOT NULL,        -- how far apart: 0 is 5 seconds, 1 a minute, 2 ten minutes
  t        INTEGER NOT NULL,        -- Unix seconds, where it begins
  cpu_avg  INTEGER NOT NULL,        -- in 1/100 percent of a core
  cpu_max  INTEGER NOT NULL,
  mem_avg  INTEGER NOT NULL,        -- in KB
  mem_max  INTEGER NOT NULL,
  tool_cpu INTEGER,                 -- the part of the programs that Claude Code runs
  tool_mem INTEGER,
  PRIMARY KEY (series, tier, t)
) WITHOUT ROWID;
";

/// The whole computer.
pub const COMPUTER: &str = "computer";
/// Seconds from one point to the next, and how long they are kept.
pub const TIERS: [(i64, i64); 3] = [(5, 3600), (60, 86_400), (600, 7 * 86_400)];
/// A clock that was wrong left points that are not over yet.
const AHEAD: i64 = 600;

/// What was measured at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// In 1/100 percent of a core.
    pub cpu: i64,
    /// In KB.
    pub mem: i64,
    pub tools: Option<(i64, i64)>,
}

/// What a client gets of a stretch of time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub t: i64,
    pub cpu: i64,
    pub cpu_max: i64,
    pub mem: i64,
    pub mem_max: i64,
    pub tools: Option<(i64, i64)>,
}

impl Point {
    pub fn of(t: i64, sample: Sample) -> Point {
        Point {
            t,
            cpu: sample.cpu,
            cpu_max: sample.cpu,
            mem: sample.mem,
            mem_max: sample.mem,
            tools: sample.tools,
        }
    }

    pub fn said(&self) -> Value {
        let (cores, bytes) = (|cpu: i64| cpu as f64 / 10_000.0, |mem: i64| mem * 1024);
        let mut said = json!({
            "t": self.t,
            "cpu": cores(self.cpu),
            "cpu_max": cores(self.cpu_max),
            "mem": bytes(self.mem),
            "mem_max": bytes(self.mem_max),
        });
        if let Some((cpu, mem)) = self.tools {
            (said["tool_cpu"], said["tool_mem"]) = (json!(cores(cpu)), json!(bytes(mem)));
        }
        said
    }
}

/// Not written yet: by series, and in each by time.
pub type Waits = BTreeMap<String, BTreeMap<i64, Sample>>;

/// Write these down, bring the longer steps up to date and take away what is over.
pub fn write(tx: &Transaction, new: &Waits, now: i64) -> rusqlite::Result<()> {
    let mut add_series = tx.prepare("INSERT OR IGNORE INTO series (key) VALUES (?)")?;
    let mut series = tx.prepare("SELECT id FROM series WHERE key = ?")?;
    let mut add =
        tx.prepare("INSERT OR REPLACE INTO sample VALUES (?1, 0, ?2, ?3, ?3, ?4, ?4, ?5, ?6)")?;
    // Of all the short ones in it, also of those from before the engine was
    // started again. Where Claude Code did not run, its programs took nothing.
    let mut sum_up = tx.prepare(
        "INSERT OR REPLACE INTO sample
         SELECT series, ?2, t / ?3 * ?3 AS start,
           CAST(AVG(cpu_avg) AS INTEGER), MAX(cpu_max), CAST(AVG(mem_avg) AS INTEGER), MAX(mem_max),
           CASE WHEN COUNT(tool_cpu) > 0 THEN SUM(tool_cpu) / COUNT(*) END,
           CASE WHEN COUNT(tool_mem) > 0 THEN SUM(tool_mem) / COUNT(*) END
         FROM sample WHERE series = ?1 AND tier = 0 AND t >= ?4 / ?3 * ?3
         GROUP BY start",
    )?;
    for (key, samples) in new {
        let Some((first, _)) = samples.first_key_value() else {
            continue;
        };
        add_series.execute([key])?;
        let id: i64 = series.query_row([key], |row| row.get(0))?;
        for (t, sample) in samples {
            let (cpu, mem) = sample.tools.unzip();
            add.execute(params![id, t, sample.cpu, sample.mem, cpu, mem])?;
        }
        for (tier, (step, _)) in TIERS.iter().enumerate().skip(1) {
            sum_up.execute(params![id, tier as i64, step, first])?;
        }
    }
    let mut over = tx.prepare(
        "DELETE FROM sample
         WHERE series IN (SELECT id FROM series) AND tier = ? AND (t <= ? OR t > ?)",
    )?;
    for (tier, (_, kept)) in TIERS.iter().enumerate() {
        over.execute(params![tier as i64, now - kept, now + AHEAD])?;
    }
    // That of a terminal goes with it. A chat can be opened again.
    tx.execute(
        "DELETE FROM series WHERE key LIKE 'term:%' AND substr(key, 6) NOT IN (SELECT id FROM session)",
        [],
    )?;
    tx.execute(
        "DELETE FROM series WHERE NOT EXISTS (SELECT 1 FROM sample WHERE sample.series = series.id)",
        [],
    )?;
    Ok(())
}

/// The points of one, the oldest first.
pub fn read(tx: &Transaction, key: &str, tier: usize, now: i64) -> rusqlite::Result<Vec<Point>> {
    let id = tx.query_row("SELECT id FROM series WHERE key = ?", [key], |row| {
        row.get::<_, i64>(0)
    });
    let Some(id) = id.optional()? else {
        return Ok(Vec::new());
    };
    let mut points = tx.prepare(
        "SELECT t, cpu_avg, cpu_max, mem_avg, mem_max, tool_cpu, tool_mem FROM sample
         WHERE series = ? AND tier = ? AND t > ? ORDER BY t",
    )?;
    let points = points.query_map(params![id, tier as i64, now - TIERS[tier].1], |row| {
        Ok(Point {
            t: row.get(0)?,
            cpu: row.get(1)?,
            cpu_max: row.get(2)?,
            mem: row.get(3)?,
            mem_max: row.get(4)?,
            tools: row.get::<_, Option<i64>>(5)?.zip(row.get(6)?),
        })
    })?;
    points.collect()
}

/// All of it.
pub fn clear(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM series", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    const NOW: i64 = 1_798_000_200; // a whole ten minutes

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys = ON; CREATE TABLE session (id TEXT)")
            .unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute_batch("INSERT INTO session VALUES ('t1'), ('t2')")
            .unwrap();
        db
    }

    fn change<T>(db: &mut Connection, change: impl Fn(&Transaction) -> rusqlite::Result<T>) -> T {
        let tx = db.transaction().unwrap();
        let made = change(&tx).unwrap();
        tx.commit().unwrap();
        made
    }

    fn sample(cpu: i64, tools: Option<i64>) -> Sample {
        Sample {
            cpu,
            mem: 10 * cpu,
            tools: tools.map(|cpu| (cpu, 10 * cpu)),
        }
    }

    fn one(key: &str, samples: impl IntoIterator<Item = (i64, Sample)>) -> Waits {
        [(key.to_string(), samples.into_iter().collect())].into()
    }

    #[test]
    fn longer_steps_have_the_average_and_the_highest() {
        let mut db = db();
        // Two halves of a minute, written apart, as when the engine was
        // started again in between. Claude Code ran in the second one.
        let first = (0..6).map(|n| (NOW + 5 * n, sample(100, None)));
        let second = (6..12).map(|n| (NOW + 5 * n, sample(300 + n, Some(200))));
        change(&mut db, |tx| {
            write(tx, &one("term:t1", first.clone()), NOW + 30)
        });
        change(&mut db, |tx| {
            write(tx, &one("term:t1", second.clone()), NOW + 60)
        });
        let read = |db: &mut Connection, tier| change(db, |tx| read(tx, "term:t1", tier, NOW + 60));
        let points = read(&mut db, 0);
        assert_eq!(points.len(), 12);
        assert_eq!(points[0], Point::of(NOW, sample(100, None)));
        let minute = Point {
            t: NOW,
            cpu: (600 + 6 * 300 + 51) / 12,
            cpu_max: 311,
            mem: (6000 + 6 * 3000 + 510) / 12,
            mem_max: 3110,
            tools: Some((100, 1000)),
        };
        assert_eq!(read(&mut db, 1), [minute]);
        assert_eq!(read(&mut db, 2), [minute]);
        // The next minute is a point of its own, and in the same ten.
        let third = one("term:t1", [(NOW + 60, sample(5000, None))]);
        change(&mut db, |tx| write(tx, &third, NOW + 61));
        let minutes = read(&mut db, 1);
        assert_eq!((minutes.len(), minutes[0]), (2, minute));
        let ten = read(&mut db, 2);
        assert_eq!((ten.len(), ten[0].cpu_max), (1, 5000));
    }

    #[test]
    fn a_week_takes_no_more_than_a_week() {
        let mut db = db();
        let count = |db: &Connection, tier: i64| -> i64 {
            let ask = "SELECT COUNT(*) FROM sample WHERE tier = ?";
            db.query_row(ask, [tier], |row| row.get(0)).unwrap()
        };
        // Eight days, the last of them with a clock that was ahead first.
        let ahead = one(COMPUTER, [(NOW + 30 * 86_400, sample(1, None))]);
        change(&mut db, |tx| write(tx, &ahead, NOW + 30 * 86_400));
        for at in (0..8 * 86_400).step_by(600) {
            let new = one(COMPUTER, [(NOW + at, sample(7, None))]);
            change(&mut db, |tx| write(tx, &new, NOW + at));
        }
        let end = NOW + 8 * 86_400;
        assert_eq!(count(&db, 0), 6);
        assert_eq!(count(&db, 1), 144);
        assert_eq!(count(&db, 2), 1008);
        let week = change(&mut db, |tx| read(tx, COMPUTER, 2, end));
        assert_eq!(week.len(), 1007);
        assert!(week.windows(2).all(|two| two[1].t - two[0].t == 600));
        // It is read by its key, not looked for.
        let plan: String = db
            .query_row(
                "EXPLAIN QUERY PLAN DELETE FROM sample
                 WHERE series IN (SELECT id FROM series) AND tier = 0 AND (t <= 5 OR t > 9)",
                [],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("series=? AND tier=?"), "{plan}");
    }

    #[test]
    fn a_closed_terminal_takes_its_points_along_and_a_chat_does_not() {
        let mut db = db();
        let mut new = one("term:t1", [(NOW, sample(1, None))]);
        for key in ["term:t2", "term:gone", "chat:gone", COMPUTER] {
            new.extend(one(key, [(NOW, sample(2, None))]));
        }
        change(&mut db, |tx| write(tx, &new, NOW));
        let has = |db: &mut Connection, now: i64| -> Vec<&str> {
            let keys = ["term:t1", "term:t2", "term:gone", "chat:gone", COMPUTER];
            let there = |key: &&str| !change(db, |tx| read(tx, key, 2, now)).is_empty();
            keys.into_iter().filter(there).collect()
        };
        assert_eq!(
            has(&mut db, NOW),
            ["term:t1", "term:t2", "chat:gone", COMPUTER]
        );
        db.execute("DELETE FROM session WHERE id = 't2'", [])
            .unwrap();
        change(&mut db, |tx| write(tx, &Waits::new(), NOW + 60));
        assert_eq!(has(&mut db, NOW), ["term:t1", "chat:gone", COMPUTER]);
        // After a week a chat has nothing left either.
        let late = NOW + 7 * 86_400;
        change(&mut db, |tx| {
            write(tx, &one("term:t1", [(late, sample(1, None))]), late)
        });
        let left = "SELECT group_concat(key) FROM series";
        let left: String = db.query_row(left, [], |row| row.get(0)).unwrap();
        assert_eq!(left, "term:t1");
        change(&mut db, clear);
        let left = "SELECT (SELECT COUNT(*) FROM series) + (SELECT COUNT(*) FROM sample)";
        assert_eq!(
            db.query_row(left, [], |row| row.get::<_, i64>(0)).unwrap(),
            0
        );
    }

    #[test]
    fn a_client_gets_cores_and_bytes() {
        let point = Point::of(NOW, sample(12_345, None)).said();
        let same = json!({ "t": NOW, "cpu": 1.2345, "cpu_max": 1.2345, "mem": 126_412_800, "mem_max": 126_412_800 });
        assert_eq!(point, same);
        let point = Point::of(NOW, sample(50, Some(20))).said();
        assert_eq!(
            (&point["tool_cpu"], &point["tool_mem"]),
            (&json!(0.002), &json!(204_800))
        );
    }
}
