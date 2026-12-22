//! The numbers, kept in the plugin's storage: a key for each year, since one value holds up to 64 KB, with the month
//! and the words of each post.

use std::collections::{BTreeMap, BTreeSet};

use anvilpress_plugin::Document;
use anvilpress_plugin::prelude::*;

/// By post id: the month (1 to 12) and the number of words...
type Year = BTreeMap<u64, (u8, u64)>;

#[derive(Default)]
pub struct Stats {
    years: BTreeMap<u16, Year>,
    changed: BTreeSet<u16>,
}

#[derive(Clone, Copy, Default)]
pub struct Total {
    pub posts: u64,
    pub words: u64,
}

impl Stats {
    pub fn load() -> Result<Self> {
        let mut years = BTreeMap::new();
        for year in storage::get::<Vec<u16>>("years")?.unwrap_or_default() {
            years.insert(year, storage::get(&key(year))?.unwrap_or_default());
        }

        Ok(Self {
            years,
            changed: BTreeSet::new(),
        })
    }

    /// No posts at all, to count from the start...
    pub fn cleared(self) -> Self {
        Self {
            changed: self.years.keys().copied().collect(),
            years: self.years.into_keys().map(|year| (year, Year::new())).collect(),
        }
    }

    /// Writes the years that changed. Two posts saved at the same moment may overwrite each other's numbers; counting
    /// again puts them right...
    pub fn save(self) -> Result<()> {
        for year in &self.changed {
            storage::set(&key(*year), &self.years[year])?;
        }
        if !self.changed.is_empty() {
            storage::set("years", &self.years.keys().collect::<Vec<_>>())?;
        }

        Ok(())
    }

    /// Counts a post the site shows; one it doesn't (a draft, one in the trash) is taken out...
    pub fn update(&mut self, post: &Entry) {
        match &post.published_at_local {
            Some(date) if post.url.is_some() => self.count(post.id, date, &post.content),
            _ => self.remove(post.id),
        }
    }

    /// Counts a post in the month of `date`, which is on the site's clock: a post from the first minutes of March
    /// may still be February's in UTC...
    pub fn count(&mut self, id: u64, date: &str, content: &Document) {
        self.remove(id);
        let Some((year, month)) = month_of(date) else {
            return;
        };
        let words = content.plain_text().split_whitespace().count() as u64;
        self.years.entry(year).or_default().insert(id, (month, words));
        self.changed.insert(year);
    }

    pub fn remove(&mut self, id: u64) {
        for (year, posts) in &mut self.years {
            if posts.remove(&id).is_some() {
                self.changed.insert(*year);
            }
        }
    }

    pub fn total(&self) -> Total {
        sum(self.years.values().flat_map(BTreeMap::values))
    }

    /// The years with posts, the latest first...
    pub fn years(&self) -> Vec<u16> {
        self.years
            .iter()
            .rev()
            .filter(|(_, posts)| !posts.is_empty())
            .map(|(year, _)| *year)
            .collect()
    }

    /// January to December of a year...
    pub fn year(&self, year: u16) -> [Total; 12] {
        let posts = self.years.get(&year);

        std::array::from_fn(|index| {
            sum(posts
                .into_iter()
                .flat_map(BTreeMap::values)
                .filter(|(month, _)| usize::from(*month) == index + 1))
        })
    }

    /// The months with posts, the latest first: `2026-12` and its numbers...
    pub fn months(&self) -> Vec<(String, Total)> {
        self.years()
            .into_iter()
            .flat_map(|year| {
                let months = self.year(year).into_iter().enumerate().rev();
                months.map(move |(index, total)| (format!("{year}-{:02}", index + 1), total))
            })
            .filter(|(_, total)| total.posts > 0)
            .collect()
    }
}

fn key(year: u16) -> String {
    format!("year:{year}")
}

fn sum<'a>(posts: impl Iterator<Item = &'a (u8, u64)>) -> Total {
    posts.fold(Total::default(), |total, (_, words)| Total {
        posts: total.posts + 1,
        words: total.words + words,
    })
}

/// The year and the month of a date such as `2026-12-21T11:30:00+02:00`...
pub fn month_of(date: &str) -> Option<(u16, u8)> {
    let mut parts = date.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok().filter(|month| (1..=12).contains(month))?;

    Some((year, month))
}
