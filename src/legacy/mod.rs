//! Superseded detector, calibration, batch-render and review generation.
//!
//! The editor does not use this module. Comparison and release-gate binaries, historical
//! reports and the saved calibration section of project files still do.
mod calibration;
pub(crate) mod detector;
pub(crate) mod engine;
mod joint_detector;
#[cfg(test)]
pub(crate) use joint_detector::JointFacts;
mod prepared_analysis;
mod review;

pub use calibration::{CalibrationExample, CalibrationKind, OwnershipSettings};
pub use engine::{
    Decision, Region, RunRequest, RunResult, analyze_preview, run, run_with_ownership,
    run_with_parameters, run_with_progress,
};
pub use prepared_analysis::{
    JointDiagnostics, LegacyPreview, PreviewCache, PreviewCacheStats, preview_stage,
};
pub use review::{Comparison, ReportedDecision, ReviewRegion, ReviewWorkspace};

/// A range this detector leaves at unity. The editor has no protections.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Protection {
    pub track: Option<usize>,
    pub start: crate::TimePosition,
    pub end: crate::TimePosition,
}
