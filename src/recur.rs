//! Recurrence rules: daily | weekdays | weekly | weekly:mon,thu | monthly | monthly:15 | every:N | yearly

use anyhow::{Result, bail};
use chrono::{Datelike, Duration, NaiveDate};

pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

pub fn normalize(rule: Option<&str>) -> Result<Option<String>> {
    let Some(rule) = rule else { return Ok(None) };
    let r: String = rule.trim().to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let r = match r.as_str() {
        "" | "none" | "null" | "never" => return Ok(None),
        "everyday" | "day" => "daily".to_string(),
        "week" => "weekly".into(),
        "month" => "monthly".into(),
        "year" | "annually" | "annual" => "yearly".into(),
        "weekday" => "weekdays".into(),
        "biweekly" | "fortnightly" => "every:14".into(),
        _ => r,
    };
    if matches!(r.as_str(), "daily" | "weekdays" | "weekly" | "monthly" | "yearly") {
        return Ok(Some(r));
    }
    if let Some(days) = r.strip_prefix("weekly:") {
        let mut idx: Vec<usize> = days
            .split(',')
            .filter_map(|d| DAYS.iter().position(|x| d.starts_with(x)))
            .collect();
        idx.sort();
        idx.dedup();
        if idx.is_empty() {
            return Ok(Some("weekly".into()));
        }
        return Ok(Some(format!("weekly:{}", idx.iter().map(|i| DAYS[*i]).collect::<Vec<_>>().join(","))));
    }
    if let Some(n) = r.strip_prefix("monthly:") {
        return Ok(Some(match n.parse::<u32>() {
            Ok(n) => format!("monthly:{}", n.clamp(1, 31)),
            Err(_) => "monthly".into(),
        }));
    }
    if let Some(n) = r.strip_prefix("every:") {
        let n: u32 = n.trim_end_matches('d').parse().unwrap_or(0);
        if n == 0 {
            bail!("bad recurrence {rule:?}");
        }
        return Ok(Some(format!("every:{n}")));
    }
    bail!("unknown recurrence rule {rule:?} (use daily, weekdays, weekly:mon,thu, monthly:15, every:N, yearly)")
}

fn days_in_month(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (NaiveDate::from_ymd_opt(ny, nm, 1).unwrap() - Duration::days(1)).day()
}

fn month_day(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day.min(days_in_month(y, m))).unwrap()
}

fn add_month(d: NaiveDate, day: u32) -> NaiveDate {
    let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    month_day(y, m, day)
}

/// First occurrence on or after `day` (for rules pinned to specific weekdays / month days).
pub fn first_on_or_after(rule: &str, day: NaiveDate) -> NaiveDate {
    if rule == "weekdays" || rule.starts_with("weekly:") || rule.starts_with("monthly:") {
        next_after(rule, day - Duration::days(1))
    } else {
        day
    }
}

/// Next occurrence strictly after `cur`.
pub fn next_after(rule: &str, cur: NaiveDate) -> NaiveDate {
    match rule {
        "daily" => cur + Duration::days(1),
        "weekdays" => {
            let mut d = cur + Duration::days(1);
            while d.weekday().num_days_from_monday() >= 5 {
                d += Duration::days(1);
            }
            d
        }
        "weekly" => cur + Duration::days(7),
        "monthly" => add_month(cur, cur.day()),
        "yearly" => NaiveDate::from_ymd_opt(cur.year() + 1, cur.month(), cur.day())
            .unwrap_or_else(|| NaiveDate::from_ymd_opt(cur.year() + 1, cur.month(), 28).unwrap()),
        r if r.starts_with("weekly:") => {
            let wanted: Vec<u32> = r[7..]
                .split(',')
                .filter_map(|d| DAYS.iter().position(|x| x == &d).map(|i| i as u32))
                .collect();
            let mut d = cur + Duration::days(1);
            for _ in 0..7 {
                if wanted.contains(&d.weekday().num_days_from_monday()) {
                    break;
                }
                d += Duration::days(1);
            }
            d
        }
        r if r.starts_with("monthly:") => {
            let day: u32 = r[8..].parse().unwrap_or(1);
            let this = month_day(cur.year(), cur.month(), day);
            if this > cur { this } else { add_month(cur, day) }
        }
        r if r.starts_with("every:") => cur + Duration::days(r[6..].parse::<i64>().unwrap_or(1)),
        _ => cur + Duration::days(1),
    }
}

pub fn describe(rule: &str) -> String {
    if let Some(days) = rule.strip_prefix("weekly:") {
        let names: Vec<String> = days
            .split(',')
            .map(|d| {
                let mut c = d.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            })
            .collect();
        return format!("every {}", names.join(", "));
    }
    if let Some(n) = rule.strip_prefix("monthly:") {
        let n: u32 = n.parse().unwrap_or(1);
        let suffix = if (11..=13).contains(&n) {
            "th"
        } else {
            match n % 10 {
                1 => "st",
                2 => "nd",
                3 => "rd",
                _ => "th",
            }
        };
        return format!("monthly on the {n}{suffix}");
    }
    if let Some(n) = rule.strip_prefix("every:") {
        return if n == "2" { "every other day".into() } else { format!("every {n} days") };
    }
    rule.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    #[test]
    fn rules() {
        assert_eq!(normalize(Some("Weekly: Monday, thu")).unwrap().unwrap(), "weekly:mon,thu");
        assert_eq!(next_after("weekdays", d("2026-12-04")), d("2026-12-07"));
        assert_eq!(next_after("weekly:mon,thu", d("2026-11-30")), d("2026-12-03"));
        assert_eq!(next_after("monthly:31", d("2027-01-31")), d("2027-02-28"));
        assert_eq!(next_after("monthly:1", d("2026-12-01")), d("2027-01-01"));
        assert_eq!(next_after("monthly:15", d("2026-12-01")), d("2026-12-15"));
        assert_eq!(next_after("every:3", d("2026-12-30")), d("2027-01-02"));
        assert_eq!(first_on_or_after("weekly:sat", d("2026-11-30")), d("2026-12-05"));
        assert_eq!(first_on_or_after("monthly:1", d("2026-11-30")), d("2026-12-01"));
        assert_eq!(first_on_or_after("monthly:30", d("2026-11-30")), d("2026-11-30"));
        assert_eq!(first_on_or_after("daily", d("2026-11-30")), d("2026-11-30"));
        assert!(normalize(Some("whenever")).is_err());
    }
}
