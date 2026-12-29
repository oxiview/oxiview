//! Shared checkpoints for the headless and browser Gallery journeys.
//! The probes supply observations only at scripted input boundaries.

use crate::{COUNT, DEFAULT_NAME};

pub(super) const REPLACEMENT: &str = "Design Studio";

pub(super) fn first_row(
    total: usize,
    first: usize,
    viewport: [f64; 4],
    row: [f64; 4],
) -> Result<(), &'static str> {
    let [left, top, right, bottom] = viewport;
    let [row_left, row_top, row_right, row_bottom] = row;
    let tolerance = 0.01;
    if total == COUNT
        && first == 0
        && row_left >= left - tolerance
        && row_top >= top - tolerance
        && row_right <= right + tolerance
        && row_bottom <= bottom + tolerance
        && row_right > row_left
        && row_bottom > row_top
    {
        Ok(())
    } else {
        Err("The first virtual row did not lay out inside the viewport")
    }
}

pub(super) fn form(
    step: &str,
    name: &str,
    invalid: bool,
    busy: bool,
    pending: Option<&str>,
) -> Result<(), &'static str> {
    let expected = match step {
        "invalid" => ("Studio!", true, false, None),
        "pending" => (REPLACEMENT, false, true, Some(REPLACEMENT)),
        "finished" => (REPLACEMENT, false, false, None),
        "reset" => (DEFAULT_NAME, false, false, None),
        _ => return Err("Unknown Gallery form checkpoint"),
    };
    if (name, invalid, busy, pending) == expected {
        Ok(())
    } else {
        Err("Gallery name, validation, busy state or pending value diverged")
    }
}

pub(super) fn last_row(first: usize, last: usize) -> Result<(), &'static str> {
    if first > 0 && first < last && last == COUNT {
        Ok(())
    } else {
        Err("The records viewport did not advance to the final row")
    }
}
