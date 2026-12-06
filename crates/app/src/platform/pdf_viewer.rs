//! "Open PDFs in Arkeo": Arkeo in Windows' "Open with" list for `.pdf` files, which starts the
//! viewer window (`viewer.rs`). Only the user's choice in Windows' Settings makes it the default.
//!
//! What shared code needs of it: following the setting, and a line for a bug report. On Windows
//! these are the registry keys of `arkeo_core::pdf_viewer` (`platform/windows/pdf_viewer.rs`); the
//! uninstaller takes the entry out itself.

#[cfg(windows)]
pub(crate) use super::windows::pdf_viewer::{describe, follow_setting};
