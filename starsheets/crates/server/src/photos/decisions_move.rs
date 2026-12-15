//! Card 332 slice S5a (tests first): stubs only, so the tests compile and fail by assertion.
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default)]
pub struct Report {
    pub written: usize,
    pub counts: BTreeMap<String, (usize, usize)>,
    pub skipped: Vec<String>,
    pub problems: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }
    pub fn text(&self) -> String {
        format!("{self:?}")
    }
}

pub fn export(_c: &Connection, _since: i64) -> rusqlite::Result<Vec<u8>> {
    Ok(Vec::new())
}

pub fn check(_c: &Connection, _file: &[u8], _skipped: Vec<String>) -> rusqlite::Result<Report> {
    Ok(Report::default())
}

pub fn run(_c: &Connection) -> rusqlite::Result<Report> {
    Ok(Report::default())
}

pub fn dry_run(_p: &Path) -> Result<Report, String> {
    Ok(Report::default())
}
