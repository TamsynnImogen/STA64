//! The marks the client itself makes for the test bench, beside the sim's.

/// Marks the renderer and the front end make, as `render.*` kinds (UI-06: `render.menu.*`).
/// A scene without a sim bench writes these alone; with one they follow the sim marks.
#[derive(bevy::prelude::Resource, Default, Debug)]
pub struct RenderMarks(pub Vec<sta_bench::marks::Mark>);

impl RenderMarks {
    /// The marks file's lines, in the sim marks' format (`TICK KIND k=v ...`).
    pub fn text(&self) -> String {
        sta_bench::marks::render_with(&self.0, |id| format!("#{}", id.0))
    }

    /// The kinds made so far with their fields, `kind k=v k=v` per mark, for checks.
    pub fn lines(&self) -> Vec<String> {
        self.text().lines().map(|l| l.split_whitespace().skip(1).collect::<Vec<_>>().join(" ")).collect()
    }
}
