// SPDX-License-Identifier: GPL-3.0-or-later

//! GPU acceleration in the app: the Performance switch and its status line,
//! the live tag beside the search rate, and the one-time note that a search
//! was sped up.
//!
//! What the user reads is decided in [`setting`] and [`search`], which touch
//! no widget and no engine. [`row`] and [`indicator`] draw it, and [`link`]
//! keeps every engine call that can block off the GTK thread.

pub mod indicator;
pub mod link;
pub mod row;
pub mod search;
pub mod setting;
#[cfg(test)]
mod widget_tests;

pub use indicator::GpuIndicator;
pub use link::GpuLink;
pub use row::GpuRow;
pub use search::SearchReport;
