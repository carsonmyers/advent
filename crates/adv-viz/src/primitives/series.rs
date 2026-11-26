use super::common::*;
use crate::{VizError, ViewState};
use adv_protocol::views::{SeriesData, SeriesOp, kinds};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// State of a `series` view: named numeric series plotted against their index, sorted by name.
/// `clear` with a name removes that series (no error if missing); without a name removes all.
#[derive(Debug, Clone, Default)]
pub struct SeriesState {
    props: Value,
    series: BTreeMap<String, Vec<f64>>,
}

impl SeriesState {
    pub fn new(props: Value) -> Self {
        Self { props, ..Default::default() }
    }
    pub fn props(&self) -> &Value {
        &self.props
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.series.keys().map(|s| s.as_str())
    }
    pub fn get(&self, name: &str) -> Option<&[f64]> {
        self.series.get(name).map(|v| v.as_slice())
    }
    /// `(name, values)` by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[f64])> {
        self.series.iter().map(|(k, v)| (k.as_str(), v.as_slice()))
    }
    /// Number of series.
    pub fn len(&self) -> usize {
        self.series.len()
    }
    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }
    /// Length of the longest series (the x extent).
    pub fn max_len(&self) -> usize {
        self.series.values().map(|v| v.len()).max().unwrap_or(0)
    }
    /// `(min, max)` over all finite values, if any.
    pub fn y_range(&self) -> Option<(f64, f64)> {
        self.series.values().flatten().filter(|v| v.is_finite()).fold(None, |acc, &v| match acc {
            None => Some((v, v)),
            Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
        })
    }
    pub fn to_json(&self) -> Value {
        json!({ "series": self.series })
    }
}

impl ViewState for SeriesState {
    state_boilerplate!(kinds::SERIES);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: SeriesData = de(data).map_err(|m| bad(kinds::SERIES, format!("snapshot: {m}")))?;
        self.series = d.series;
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::SERIES, ops, |op| {
            match de::<SeriesOp>(op)? {
                SeriesOp::Push { name, v } => self.series.entry(name).or_default().push(v),
                SeriesOp::Clear { name: Some(n) } => {
                    self.series.remove(&n);
                }
                SeriesOp::Clear { name: None } => self.series.clear(),
            }
            Ok(())
        })
    }

    fn approx_bytes(&self) -> usize {
        64 + self.series.iter().map(|(k, v)| 64 + k.len() + v.capacity() * 8).sum::<usize>()
    }
}
