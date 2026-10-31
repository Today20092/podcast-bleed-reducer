//! Optional actual-editor/ABI exercise. No private plugin state or consent hook.
use super::{
    Instance,
    native_editor::{self, Action, Window},
    process_audio,
};
use std::{
    ptr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use vst3::{
    Class, ComPtr, ComRef, ComWrapper,
    Steinberg::{Vst::*, *},
};

struct Frame(usize);
impl Class for Frame {
    type Interfaces = (IPlugFrame,);
}
impl IPlugFrameTrait for Frame {
    unsafe fn resizeView(&self, view: *mut IPlugView, size: *mut ViewRect) -> tresult {
        if size.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: the plugin supplies the view/rectangle for this synchronous callback.
        unsafe {
            let Some(view) = ComRef::from_raw(view) else {
                return kInvalidArgument;
            };
            if native_editor::resize(
                self.0,
                (*size).right - (*size).left,
                (*size).bottom - (*size).top,
            ) {
                view.onSize(size)
            } else {
                kResultFalse
            }
        }
    }
}

const PENDING: u64 = 1 << 63;
// Public VST3 ID for stable `smart_gate_range`, using pinned nice-plug 0.4.2's
// documented-in-source Rabin fingerprint (wrapper/util.rs::hash_param_id).
const RANGE_ID: ParamID = 815_488_255;

#[derive(Clone, Copy, Debug)]
struct Limits {
    minimum_gain: f32,
    final_gain_exclusive: f32,
}
impl Limits {
    fn legacy() -> Self {
        Self {
            minimum_gain: 0.50,
            final_gain_exclusive: 0.6,
        }
    }
    fn range(maximum_db: f64) -> Result<Self, String> {
        let floor = 10.0_f64.powf(-maximum_db / 20.0) as f32;
        if !maximum_db.is_finite() || maximum_db < 0.0 || !floor.is_finite() || floor <= 0.0 {
            return Err("Range metadata has no finite positive gain floor".into());
        }
        // All valid current Range settings can be changed by real GUI edits.
        // Bound against the declared maximum; report actual current Range after rendering.
        Ok(Self {
            minimum_gain: floor * (1.0 - 1.0e-5),
            final_gain_exclusive: 1.0,
        })
    }
}
struct PendingEdits(Vec<(ParamID, AtomicU64)>);
impl PendingEdits {
    fn new(ids: &[ParamID]) -> Self {
        Self(ids.iter().map(|&id| (id, AtomicU64::new(0))).collect())
    }
    fn slot(&self, id: ParamID) -> Option<&AtomicU64> {
        self.0
            .iter()
            .find(|entry| entry.0 == id)
            .map(|entry| &entry.1)
    }
}
struct Handler {
    pending: Arc<PendingEdits>,
}
impl Class for Handler {
    type Interfaces = (IComponentHandler,);
}
impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, id: ParamID) -> tresult {
        if self.pending.slot(id).is_some() {
            kResultOk
        } else {
            kInvalidArgument
        }
    }
    unsafe fn performEdit(&self, id: ParamID, value: f64) -> tresult {
        let Some(slot) = self.pending.slot(id) else {
            return kInvalidArgument;
        };
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return kInvalidArgument;
        }
        slot.store(value.to_bits() | PENDING, Ordering::Release);
        kResultOk
    }
    unsafe fn endEdit(&self, id: ParamID) -> tresult {
        if self.pending.slot(id).is_some() {
            kResultOk
        } else {
            kInvalidArgument
        }
    }
    unsafe fn restartComponent(&self, _: i32) -> tresult {
        kNotImplemented
    }
}
struct Point {
    id: ParamID,
    value: f64,
}
impl Class for Point {
    type Interfaces = (IParamValueQueue,);
}
impl IParamValueQueueTrait for Point {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id
    }
    unsafe fn getPointCount(&self) -> i32 {
        1
    }
    unsafe fn getPoint(&self, index: i32, offset: *mut i32, value: *mut f64) -> tresult {
        if index != 0 || offset.is_null() || value.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: validated caller-owned output pointers are written synchronously.
        unsafe {
            *offset = 0;
            *value = self.value;
        }
        kResultOk
    }
    unsafe fn addPoint(&self, _: i32, _: f64, _: *mut i32) -> tresult {
        kNotImplemented
    }
}
struct Changes(Vec<ComPtr<IParamValueQueue>>);
impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}
impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        self.0.len() as i32
    }
    unsafe fn getParameterData(&self, index: i32) -> *mut IParamValueQueue {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.0.get(index))
            .map_or(ptr::null_mut(), ComPtr::as_ptr)
    }
    unsafe fn addParameterData(&self, _: *const ParamID, _: *mut i32) -> *mut IParamValueQueue {
        ptr::null_mut()
    }
}

fn take_changes(pending: &PendingEdits) -> Option<ComPtr<IParameterChanges>> {
    // Host-side storage is built before entering the plugin's process callback.
    let points: Vec<_> = pending
        .0
        .iter()
        .filter_map(|(id, slot)| {
            let edit = slot.swap(0, Ordering::AcqRel);
            if edit & PENDING == 0 {
                None
            } else {
                Some(
                    ComWrapper::new(Point {
                        id: *id,
                        value: f64::from_bits(edit & !PENDING),
                    })
                    .to_com_ptr::<IParamValueQueue>()
                    .unwrap(),
                )
            }
        })
        .collect();
    (!points.is_empty()).then(|| {
        ComWrapper::new(Changes(points))
            .to_com_ptr::<IParameterChanges>()
            .unwrap()
    })
}

#[derive(Debug)]
struct Report {
    frames: usize,
    min_gain: f32,
    max_gain: f32,
    last_gain: f32,
    latency: u32,
    tail: u32,
    limits: Limits,
}
fn render(
    processor: &ComPtr<IAudioProcessor>,
    pending: &PendingEdits,
    armed: bool,
    limits: Limits,
) -> Result<Report, String> {
    const REFERENCE: f32 = 1.0 / 8192.0;
    let mut report = Report {
        frames: 0,
        min_gain: 1.0,
        max_gain: 0.0,
        last_gain: 1.0,
        latency: 0,
        tail: 0,
        limits,
    };
    for start in (0..36_000).step_by(256) {
        let frames = (36_000 - start).min(256);
        let markers: Vec<_> = (start..start + frames)
            .map(|i| {
                if i % 257 == 0 {
                    REFERENCE / 2.0
                } else if i % 251 == 0 {
                    -REFERENCE / 4.0
                } else {
                    0.0
                }
            })
            .collect();
        let mut input = vec![vec![REFERENCE; frames], markers.clone()];
        let mut output = vec![vec![f32::NAN; frames]; 2];
        let changes = take_changes(pending);
        // SAFETY: the processor and all process/parameter buffers remain live through the call.
        let result = unsafe {
            process_audio(
                processor,
                &mut input,
                &mut output,
                ProcessModes_::kOffline,
                false,
                changes.as_ref().map_or(ptr::null_mut(), ComPtr::as_ptr),
            )
        };
        if result != kResultOk {
            return Err(format!("VST3 process returned {result}"));
        }
        for (frame, marker) in markers.iter().enumerate() {
            let gain = output[0][frame] / REFERENCE;
            if !gain.is_finite()
                || !(report.limits.minimum_gain..=1.0).contains(&gain)
                || output[1][frame].to_bits() != (marker * gain).to_bits()
            {
                return Err("Nonfinite/out-of-range gain or shifted stereo marker".into());
            }
            if !armed
                && (output[0][frame].to_bits() != REFERENCE.to_bits()
                    || output[1][frame].to_bits() != marker.to_bits())
            {
                return Err("Unarmed baseline changed input".into());
            }
            report.min_gain = report.min_gain.min(gain);
            report.max_gain = report.max_gain.max(gain);
            report.last_gain = gain;
        }
        report.frames += frames;
    }
    // SAFETY: the active processor stays owned by the worker throughout this render.
    unsafe {
        report.latency = processor.getLatencySamples();
        report.tail = processor.getTailSamples();
    }
    if report.latency != 0 || report.tail != 0 {
        return Err(format!("Unexpected latency/tail: {report:?}"));
    }
    if armed && report.last_gain >= report.limits.final_gain_exclusive {
        return Err(format!(
            "No qualified attenuation; arm the real editor, disable bypass and use a nonzero Range if declared: {report:?}"
        ));
    }
    Ok(report)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ConsentCheck,
    GuiPreview,
}

pub fn run(instance: &Instance, mode: Mode) -> Result<(), String> {
    let preview = mode == Mode::GuiPreview;
    // SAFETY: this live controller supplies its actual declared IDs and unique SDK bypass flag.
    let (ids, bypass) = unsafe { instance.parameters()? };
    let range = !preview && ids.contains(&RANGE_ID);
    let limits = if range {
        // SAFETY: actual public parameter conversion runs on the controller's GUI thread.
        unsafe {
            let minimum = instance.controller.normalizedParamToPlain(RANGE_ID, 0.0);
            let maximum = instance.controller.normalizedParamToPlain(RANGE_ID, 1.0);
            if minimum != 0.0 {
                return Err("Unsupported Range minimum; expected 0 dB".into());
            }
            let limits = Limits::range(maximum)?;
            println!(
                "NATIVE_RANGE_SCHEMA: id {RANGE_ID}, maximum_db {maximum}, allowed_floor {}",
                limits.minimum_gain
            );
            limits
        }
    } else {
        Limits::legacy()
    };
    let pending = Arc::new(PendingEdits::new(&ids));
    // SAFETY: these main-thread ABI calls configure this retained instance before processing starts.
    unsafe {
        if preview {
            if instance.controller.getParamNormalized(bypass) != 1.0 {
                return Err("GUI preview requires the plugin's default bypass on".into());
            }
        } else {
            instance.bypass(false);
        }
    }
    let handler = ComWrapper::new(Handler {
        pending: Arc::clone(&pending),
    })
    .to_com_ptr::<IComponentHandler>()
    .unwrap();
    let (commands, requests) = mpsc::channel::<bool>();
    let (reports, results) = mpsc::channel();
    let mut worker = None;
    let mut window = None;
    let mut view: Option<ComPtr<IPlugView>> = None;
    let mut frame: Option<ComPtr<IPlugFrame>> = None;
    let mut attached = false;
    let outcome: Result<(), String> = (|| {
        // SAFETY: setup uses valid stereo buses and a retained component handler.
        unsafe {
            if instance.controller.setComponentHandler(handler.as_ptr()) != kResultOk {
                return Err("Cannot install GUI parameter handler".into());
            }
            let mut arrangement = SpeakerArr::kStereo;
            if instance
                .processor
                .setBusArrangements(&mut arrangement, 1, &mut arrangement, 1)
                != kResultOk
            {
                return Err("Cannot configure stereo".into());
            }
            for direction in [BusDirections_::kInput, BusDirections_::kOutput] {
                if instance
                    .component
                    .activateBus(MediaTypes_::kAudio, direction, 0, 1)
                    != kResultOk
                {
                    return Err("Cannot activate audio bus".into());
                }
            }
            let mut setup = ProcessSetup {
                processMode: ProcessModes_::kOffline,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32,
                maxSamplesPerBlock: 256,
                sampleRate: 48_000.0,
            };
            if instance.processor.setupProcessing(&mut setup) != kResultOk
                || instance.component.setActive(1) != kResultOk
            {
                return Err("Cannot prepare Gate".into());
            }
        }
        if !preview {
            let processor = instance.processor.clone();
            let pending = Arc::clone(&pending);
            worker = Some(std::thread::spawn(move || {
                // SAFETY: this sole processing thread owns all process/start/stop calls.
                unsafe {
                    if processor.setProcessing(1) != kResultOk {
                        let _ = reports.send(Err("Cannot start processing".into()));
                        return;
                    }
                }
                let _ = reports.send(render(&processor, &pending, false, limits));
                while let Ok(run) = requests.recv() {
                    if !run {
                        break;
                    }
                    let _ = reports.send(render(&processor, &pending, true, limits));
                }
                // SAFETY: no process call remains in flight on this sole processing thread.
                unsafe {
                    assert_eq!(processor.setProcessing(0), kResultOk);
                }
            }));
            let baseline = results
                .recv_timeout(Duration::from_secs(10))
                .map_err(|error| error.to_string())??;
            println!("NATIVE_UNARMED_BASELINE: {baseline:?}");
        }
        window = Some(Window::new(!preview)?);
        let parent = window.as_ref().unwrap();
        // SAFETY: the real editor, host frame and parent survive until explicit detach below.
        unsafe {
            view = ComPtr::from_raw(instance.controller.createView(c"editor".as_ptr()));
            let editor = view.as_ref().ok_or("Cannot create Gate editor")?;
            frame = ComWrapper::new(Frame(parent.handle() as usize)).to_com_ptr();
            if editor.isPlatformTypeSupported(c"HWND".as_ptr()) != kResultOk
                || editor.setFrame(frame.as_ref().unwrap().as_ptr()) != kResultOk
                || editor.attached(parent.handle(), c"HWND".as_ptr()) != kResultOk
            {
                return Err("Cannot attach real Gate editor".into());
            }
        }
        attached = true;
        if preview {
            println!(
                "GUI_PREVIEW_READY: default bypass on, unarmed; no audio processing/device. Close this window when finished."
            );
        } else {
            println!(
                "NATIVE_EDITOR_READY: processing started; click the real Arm button, then Run armed ABI check. No audio device is opened."
            );
        }
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut busy = false;
        let mut passed = false;
        while preview || Instant::now() < deadline {
            match parent.pump() {
                Some(Action::Close) => break,
                Some(Action::Run) if !preview && !busy => {
                    commands.send(true).map_err(|error| error.to_string())?;
                    busy = true;
                }
                _ => {}
            }
            if !preview {
                match results.try_recv() {
                    Ok(Ok(report)) => {
                        if range {
                            // SAFETY: render is complete; read the real controller's last applied Range.
                            let value = unsafe {
                                instance.controller.normalizedParamToPlain(
                                    RANGE_ID,
                                    instance.controller.getParamNormalized(RANGE_ID),
                                )
                            };
                            let floor = 10.0_f64.powf(-value / 20.0);
                            println!(
                                "NATIVE_RANGE_AFTER_RENDER: plain_db {value}, current_floor {}",
                                floor
                            );
                            if !value.is_finite()
                                || value <= 0.0
                                || !floor.is_finite()
                                || f64::from(report.last_gain) < floor * (1.0 - 1.0e-5)
                            {
                                eprintln!(
                                    "NATIVE_CHECK_UNQUALIFIED: final gain/current Range mismatch or zero Range: {report:?}"
                                );
                                busy = false;
                                continue;
                            }
                        }
                        println!("NATIVE_ARMED_OUTPUT: {report:?}");
                        passed = true;
                        busy = false;
                    }
                    Ok(Err(error)) => {
                        eprintln!("NATIVE_CHECK_UNQUALIFIED: {error}");
                        busy = false;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        return Err("Processing worker ended unexpectedly".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        if preview || passed {
            Ok(())
        } else {
            Err("No qualified real-editor armed render completed before close/timeout".into())
        }
    })();
    let _ = commands.send(false);
    let mut teardown_ok = true;
    if let Some(worker) = worker
        && worker.join().is_err()
    {
        eprintln!("Native processing worker panicked");
        teardown_ok = false;
    }
    // SAFETY: processing has stopped; detach/release UI before destroying its parent and component.
    unsafe {
        if let Some(editor) = &view {
            if attached && editor.removed() != kResultOk {
                teardown_ok = false;
            }
            if editor.setFrame(ptr::null_mut()) != kResultOk {
                teardown_ok = false;
            }
        }
        drop(view);
        drop(frame);
        drop(window);
        if instance.controller.setComponentHandler(ptr::null_mut()) != kResultOk {
            teardown_ok = false;
        }
        if instance.component.setActive(0) != kResultOk {
            teardown_ok = false;
        }
    }
    outcome?;
    if !teardown_ok {
        return Err("Native editor/audio teardown failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_limits_allow_declared_stronger_gain_but_never_unity_as_armed_proof() {
        let legacy = Limits::legacy();
        assert_eq!(
            (legacy.minimum_gain, legacy.final_gain_exclusive),
            (0.5, 0.6)
        );
        let stronger = Limits::range(18.0).unwrap();
        assert!(stronger.minimum_gain < 0.126);
        assert!(0.126 < stronger.final_gain_exclusive);
        assert!(
            0.99 < stronger.final_gain_exclusive,
            "valid weak attenuation also counts"
        );
        assert_eq!(
            stronger.final_gain_exclusive, 1.0,
            "Range0/unarmed unity cannot pass"
        );
        assert!(Limits::range(f64::NAN).is_err());
    }

    #[test]
    fn gui_edits_for_every_declared_id_reach_real_vst3_parameter_queues() {
        let pending = Arc::new(PendingEdits::new(&[7, 9, 11]));
        let handler = Handler {
            pending: Arc::clone(&pending),
        };
        // SAFETY: these direct host callbacks take only declared numeric IDs/normalized values.
        unsafe {
            for (id, value) in [(7, 0.0), (9, 0.25), (11, 0.5), (9, 0.75)] {
                assert_eq!(handler.beginEdit(id), kResultOk);
                assert_eq!(handler.performEdit(id, value), kResultOk);
                assert_eq!(handler.endEdit(id), kResultOk);
            }
            assert_eq!(handler.performEdit(99, 0.5), kInvalidArgument);
            assert_eq!(handler.performEdit(7, f64::NAN), kInvalidArgument);
            let changes = take_changes(&pending).unwrap();
            assert_eq!(changes.getParameterCount(), 3);
            for (index, (id, expected)) in [(7, 0.0), (9, 0.75), (11, 0.5)].into_iter().enumerate()
            {
                let point = ComRef::from_raw(changes.getParameterData(index as i32)).unwrap();
                assert_eq!(point.getParameterId(), id);
                assert_eq!(point.getPointCount(), 1);
                let mut offset = -1;
                let mut value = -1.0;
                assert_eq!(point.getPoint(0, &mut offset, &mut value), kResultOk);
                assert_eq!((offset, value), (0, expected));
            }
            assert!(changes.getParameterData(-1).is_null());
            assert!(changes.getParameterData(3).is_null());
        }
        assert!(
            take_changes(&pending).is_none(),
            "edits must be consumed only once"
        );
    }
}
