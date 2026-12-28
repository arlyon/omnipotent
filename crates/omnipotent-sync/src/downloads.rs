//! Durable download intent. Only authenticated catalogue rows create entries;
//! URLs and staging offsets are resolved by the owner at execution time.
use crate::{Error, Release, Result};
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub publisher: String,
    pub id: String,
    pub generation: u64,
    pub sha256: String,
}
impl Target {
    pub fn new(publisher: &str, r: &Release) -> Self {
        Self {
            publisher: publisher.into(),
            id: r.id.clone(),
            generation: r.generation,
            sha256: r.sha256.clone(),
        }
    }
    pub fn check(&self, publisher: &str, r: &Release) -> Result<()> {
        if self.publisher != publisher
            || self.id != r.id
            || self.generation != r.generation
            || self.sha256 != r.sha256
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Entry {
    pub target: Target,
    pub bytes: u64,
    pub paused: bool,
    pub error: Option<String>,
    /// Derived from the durable extent or partial file, never trusted on input.
    #[serde(default)]
    pub progress: u64,
}
impl Entry {
    pub fn ready(&self) -> bool {
        !self.paused && self.error.is_none()
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Queue {
    pub paused: bool,
    pub items: Vec<Entry>,
    #[serde(default)]
    pub reserved: u64,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Operation {
    Earlier,
    Later,
    Remove,
    Retry,
    Pause,
}
impl Queue {
    pub fn next(&self) -> Option<&Entry> {
        self.items.iter().find(|i| !self.paused && i.ready())
    }
    pub fn add(&mut self, publisher: &str, r: &Release, resume: bool) -> Result<()> {
        if let Some(i) = self.items.iter_mut().find(|i| i.target.id == r.id) {
            i.target.check(publisher, r)?;
            if resume {
                i.paused = false;
                i.error = None;
            }
        } else {
            self.items.push(Entry {
                target: Target::new(publisher, r),
                bytes: r.bytes,
                paused: false,
                error: None,
                progress: 0,
            });
        }
        Ok(())
    }
    pub fn edit(&mut self, target: &Target, op: Operation, active: Option<&str>) -> Result<()> {
        let n = self
            .items
            .iter()
            .position(|row| row.target == *target)
            .ok_or(Error::NotFound)?;
        if active == Some(&target.id) {
            return Err(Error::Conflict);
        }
        match op {
            Operation::Remove => {
                self.items.remove(n);
            }
            Operation::Retry => {
                self.items[n].paused = false;
                self.items[n].error = None;
            }
            Operation::Pause => self.items[n].paused = true,
            Operation::Earlier | Operation::Later => {
                // The running transfer is displayed separately. Move across it
                // without changing its priority or interrupting its writer.
                let waiting = |&index: &usize| active != Some(self.items[index].target.id.as_str());
                let other = if matches!(op, Operation::Earlier) {
                    (0..n).rev().find(waiting)
                } else {
                    (n + 1..self.items.len()).find(waiting)
                }
                .ok_or(Error::Conflict)?;
                self.items.swap(n, other);
            }
        }
        Ok(())
    }
    pub fn clear_waiting(&mut self, active: Option<&str>) {
        self.items.retain(|x| Some(x.target.id.as_str()) == active);
        self.paused = false;
    }
    pub fn finish(&mut self, id: &str, paused: bool, cancelled: bool, error: Option<String>) {
        if paused || (!cancelled && error.is_some()) {
            if let Some(i) = self.items.iter_mut().find(|i| i.target.id == id) {
                i.paused = paused && !self.paused;
                i.error = if paused { None } else { error };
            }
        } else {
            self.items.retain(|i| i.target.id != id);
        }
    }
    pub fn measure(&self, mut sizes: impl FnMut(&Entry) -> Result<(u64, u64)>) -> Result<Self> {
        let mut q = self.clone();
        q.reserved = 0;
        for row in &mut q.items {
            let (progress, required) = sizes(row)?;
            row.progress = progress;
            q.reserved = q.reserved.checked_add(required).ok_or(Error::Space)?;
        }
        Ok(q)
    }
}
