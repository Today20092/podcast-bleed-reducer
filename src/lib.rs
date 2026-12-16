mod acoustic_transfer;
mod acoustics;
mod analysis_audio;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod analysis_session;
#[cfg(feature = "desktop-ui")]
pub mod app;
// Core builds retain mixed cache/display modules; their desktop-only helpers have no callers.
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod appearance;
mod audio_io;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod audition;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod audition_session;
mod delivery;
pub mod detector_quality;
mod editor_benchmark;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod editor_drawing;
mod editor_workflow;
mod effective_envelope;
#[cfg(feature = "desktop-ui")]
mod example_status;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod export_session;
#[cfg(feature = "desktop-ui")]
mod gain_editor;
#[cfg(feature = "desktop-ui")]
mod gui_controls;
#[cfg(feature = "desktop-ui")]
mod gui_disclosure;
#[cfg(feature = "desktop-ui")]
mod gui_icons;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod import;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod import_session;
pub mod legacy;
mod media;
mod package_check;
mod parallel;
#[cfg(feature = "desktop-ui")]
mod parameter_dial;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
pub mod performance;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod project;
pub mod release_gate;
mod session_ownership;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod shortcuts;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod sound;
mod split_take;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code, unused_imports))]
mod storage;
mod temporal_ownership;
mod timebase;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
pub mod timeline;
#[cfg(feature = "desktop-ui")]
mod timeline_canvas;
pub mod updater;
mod vad;
pub mod waveform_cache;
#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]
mod worker_lifetime;

pub use acoustic_transfer::AcousticEstimatorComparison;
pub use acoustics::{AcousticEvidenceCache, TrackAcousticFeatures, TransferStatus};
pub use analysis_audio::{
    ANALYSIS_RESAMPLER_RECIPE, ANALYSIS_SAMPLE_RATE, AUDIO_DECODER_RECIPE, AnalysisAudioIdentity,
    PreparedAnalysisAudio, prepare_analysis_audio, prepare_analysis_audio_in,
    prepare_source_analysis_audio_in,
};
pub use audio_io::{
    AudioSource, SourceMetadata, Validation, validate, validate_audio_sources,
    validate_cancellable, wav_channel_sources,
};
pub use audition::{AuditionMode, AuditionPlayback, PreparedAudio};
pub use cleanslate_ownership_model::{
    OwnershipModel, OwnershipTrainingExample, OwnershipTrainingSettings,
};
pub use delivery::{
    ExportEncoding, ExportLayout, ExportSettings, PreparedExport, PreparedSupervisedRender,
    PublishedSupervisedRender, RenderGeneration, SupervisedRenderSnapshot, export, prepare_export,
    prepare_export_in_order, prepare_export_with_settings, prepare_render, validate_export,
};
pub use editor_benchmark::{
    benchmark_editor_gain_edits, benchmark_editor_project_command, measure_editor_cancellation,
};
pub use editor_drawing::{
    GainDrawingBucket, OverviewBand, OverviewState, OwnershipOverview, visible_automatic_buckets,
    visible_gain_buckets, visible_gain_curve,
};
pub use editor_workflow::{
    AnalysisPreview, EDITOR_ANALYSIS_RECIPE, EditorAnalysisIdentity, EditorAnalysisResult,
    EditorAnalysisWorker, editor_audition_envelopes, original_envelopes, project_fade_settings,
};
pub use effective_envelope::{
    AutomaticEnvelope, BoundedGainBounds, EFFECTIVE_ENVELOPE_RECIPE, EffectiveEnvelopeCache,
    EffectiveEnvelopes, GainCursor, GainEnvelope, GainFadeSettings,
};
#[cfg(feature = "desktop-ui")]
pub use gain_editor::{GainEditorEvent, GainPointer, hit_gain_point};
pub use package_check::package_self_check;
pub use project::{
    AnalysisRecipe, BoundProtection, EnvelopePoint, GainConstraints, GainEditDraft, GainPointDrag,
    GainRegionAction, ManualGainEdit, ManualInterpolation, Project, Protection, ReferenceLabel,
    ReferenceReadiness, RenderState, ResultState, ReviewState, SourceBinding, SourceIdentity,
    SpeakerId, SpeakerMapping, TrackId, WorkflowStep, reference_readiness,
};
pub use session_ownership::{
    OWNERSHIP_FEATURE_RECIPE, OWNERSHIP_FRAME_TICKS, OwnershipCacheStats, SessionOwnership,
    SessionOwnershipCache, SessionOwnershipModels,
};
pub use sound::{AutomixParameters, SoundSettings};
pub use storage::{RenderBlocker, SourceStamp};
pub use temporal_ownership::{
    ReviewWarning, TemporalEvidence, TemporalEvidenceGrid, TemporalOwnership,
    TemporalOwnershipCache, TemporalSettings, TemporalTrackState, TemporalWarning,
};
pub use timebase::{
    Rounding, SourceTimebase, TICKS_PER_SECOND, TimePosition, TimeRange, time_from_seconds,
};
