// SPDX-License-Identifier: MIT

//! Names that set SFE apart from upstream Strata. Internal crate, asset and resource
//! names stay `strata` so upstream merges apply cleanly.

/// Provisional until the Flathub ID is chosen.
pub const APPLICATION_ID: &str = "app.sfe.Sfe";
pub const CHOOSER_APPLICATION_ID: &str = "app.sfe.Sfe.FileChooser";
pub const DISPLAY_NAME: &str = "SFE";
/// Directory name under the XDG config, state, cache, data and runtime roots.
pub const DIR_NAME: &str = "sfe";
/// The bundled application icon keeps its upstream resource name until SFE has its own art.
pub const ICON_NAME: &str = "io.github.lgse.Strata";

#[cfg(test)]
mod tests;
