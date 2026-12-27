//! Time linear in the input. The tests compare times, so only one of them measures at a time.

use std::sync::{Mutex, MutexGuard, PoisonError};

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

mod djot_import_openers;
mod format_linearity;
mod import_linearity_5397;
mod include_linearity;
mod inline_openers;
mod linearity;
mod lint_attribute_runs_6488;
mod lint_linearity;
mod profile_emptied_paragraph;
mod table_chart;
mod writer_losses_6350;
