//! Counts the requests sent to Spotify by route family and UTC day, so the
//! requests that spend the Development Mode quota can be named. Every Web API
//! route draws from one quota per developer account; Pathfinder requests are
//! counted apart under `pathfinder/<operation>`. Seven days are kept.
use crate::state::{now, save_json};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const DAYS: usize = 7;

#[derive(Default, Deserialize, Serialize)]
pub struct Usage {
    #[serde(default)]
    days: BTreeMap<String, BTreeMap<String, u64>>,
    #[serde(skip)]
    path: PathBuf,
}

impl Usage {
    pub fn load(path: &Path) -> Self {
        let mut usage: Self = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        usage.path = path.into();
        usage
    }

    pub fn count(&mut self, route: &str) {
        self.count_at(route, now());
    }

    fn count_at(&mut self, route: &str, seconds: u64) {
        let Some(day) = chrono::DateTime::from_timestamp(seconds as i64, 0)
            .map(|time| time.date_naive().to_string())
        else {
            return;
        };
        *self
            .days
            .entry(day)
            .or_default()
            .entry(crate::limits::family(route))
            .or_default() += 1;
        while self.days.len() > DAYS {
            let oldest = self.days.keys().next().cloned().unwrap_or_default();
            self.days.remove(&oldest);
        }
        // A lost count must never fail the request it describes.
        let _ = save_json(
            &self.path,
            &serde_json::to_value(&*self).unwrap_or_default(),
        );
    }

    #[cfg(test)]
    pub fn today(&self, route: &str) -> u64 {
        let day = chrono::DateTime::from_timestamp(now() as i64, 0)
            .map(|time| time.date_naive().to_string())
            .unwrap_or_default();
        self.days
            .get(&day)
            .and_then(|routes| routes.get(route))
            .copied()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_route_families_by_day_and_keeps_seven_days() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.json");
        let mut usage = Usage::load(&path);
        usage.count("/search");
        usage.count("/search");
        usage.count("/albums/0000000000000000000001");
        let restarted = Usage::load(&path);
        assert_eq!(restarted.today("search"), 2);
        assert_eq!(restarted.today("albums/*"), 1);
        let mut usage = Usage::load(&path);
        for day in 1..=10u64 {
            usage.count_at("/me/albums", day * 86400);
        }
        assert_eq!(usage.days.len(), DAYS);
        assert!(!usage.days.contains_key("1970-01-02"));
    }
}
