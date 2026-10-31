//! Optional actual-editor/ABI exercise. No private plugin state or consent hook.
use super::{
    Instance,
    native_editor::{self, Action, Window},
    process_audio,
};
use std::{
    mem, ptr,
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
#[path = "wav_preview.rs"]
mod wav_preview;
use wav_preview::WavInput;

enum Command {
    Run,
    Restart,
    Stop,
}
struct PreviewStatus {
    playing: bool,
    label: String,
}
struct PreviewInput {
    wav: Option<WavInput>,
    status: mpsc::SyncSender<PreviewStatus>,
    file_name: String,
}
fn file_clock(frames: u64) -> String {
    let tenths = frames * 10 / 48_000;
    format!(
        "{:02}:{:02}.{}",
        tenths / 600,
        tenths % 600 / 10,
        tenths % 10
    )
}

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
struct Handler {
    ids: [ParamID; 2],
    values: [Arc<AtomicU64>; 2],
}
impl Class for Handler {
    type Interfaces = (IComponentHandler,);
}
impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, id: ParamID) -> tresult {
        println!("HOST_BEGIN_EDIT: {id}");
        if self.ids.contains(&id) {
            kResultOk
        } else {
            kInvalidArgument
        }
    }
    unsafe fn performEdit(&self, id: ParamID, value: f64) -> tresult {
        let Some(index) = self.ids.iter().position(|candidate| *candidate == id) else {
            return kInvalidArgument;
        };
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return kInvalidArgument;
        }
        self.values[index].store(value.to_bits() | PENDING, Ordering::Release);
        println!("HOST_PARAMETER_EDIT: {id}={value}");
        kResultOk
    }
    unsafe fn endEdit(&self, id: ParamID) -> tresult {
        println!("HOST_END_EDIT: {id}");
        if self.ids.contains(&id) {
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
        self.0
            .get(index as usize)
            .map_or(ptr::null_mut(), ComPtr::as_ptr)
    }
    unsafe fn addParameterData(&self, _: *const ParamID, _: *mut i32) -> *mut IParamValueQueue {
        ptr::null_mut()
    }
}

#[derive(Debug)]
struct Report {
    frames: usize,
    min_gain: f32,
    max_gain: f32,
    last_gain: f32,
    latency: u32,
    tail: u32,
}
fn render(
    processor: &ComPtr<IAudioProcessor>,
    ids: [ParamID; 2],
    pending: &[Arc<AtomicU64>; 2],
    armed: bool,
) -> Result<Report, String> {
    const REFERENCE: f32 = 1.0 / 8192.0;
    let mut report = Report {
        frames: 0,
        min_gain: 1.0,
        max_gain: 0.0,
        last_gain: 1.0,
        latency: 0,
        tail: 0,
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
        let points: Vec<_> = ids
            .iter()
            .zip(pending)
            .filter_map(|(&id, value)| {
                let edit = value.swap(0, Ordering::AcqRel);
                (edit & PENDING != 0).then(|| {
                    ComWrapper::new(Point {
                        id,
                        value: f64::from_bits(edit & !PENDING),
                    })
                    .to_com_ptr::<IParamValueQueue>()
                    .unwrap()
                })
            })
            .collect();
        let changes = if !points.is_empty() {
            Some(
                ComWrapper::new(Changes(points))
                    .to_com_ptr::<IParameterChanges>()
                    .unwrap(),
            )
        } else {
            None
        };
        // SAFETY: the processor and all process/parameter buffers remain live through the call.
        let result = unsafe {
            process_audio(
                processor,
                &mut input,
                &mut output,
                ProcessModes_::kRealtime,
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
                || !(0.50..=1.0).contains(&gain)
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
        std::thread::sleep(Duration::from_secs_f64(frames as f64 / 48_000.0));
    }
    // SAFETY: the active processor stays owned by the worker throughout this render.
    unsafe {
        report.latency = processor.getLatencySamples();
        report.tail = processor.getTailSamples();
    }
    if report.latency != 0 || report.tail != 0 {
        return Err(format!("Unexpected latency/tail: {report:?}"));
    }
    if armed && report.last_gain >= 0.6 {
        return Err(format!(
            "No qualified attenuation; arm the real editor and disable bypass: {report:?}"
        ));
    }
    Ok(report)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ConsentCheck,
    GuiPreview,
    GuiPreviewCompact,
    GuiPreviewLive,
    GuiPreviewReopenCheck,
    GuiPreviewScale150,
    GuiPreviewWav,
}

fn live_preview(
    processor: &ComPtr<IAudioProcessor>,
    ids: [ParamID; 2],
    pending: &[Arc<AtomicU64>; 2],
    requests: &mpsc::Receiver<Command>,
    mut playing: bool,
    source: PreviewInput,
) -> Result<(), String> {
    let PreviewInput {
        mut wav,
        status,
        file_name,
    } = source;
    let mut sample = 0_u64;
    let mut deadline = Instant::now();
    let period = Duration::from_secs_f64(256.0 / 48_000.0);
    let mut input = vec![vec![0.0; 256]; 2];
    let mut output = input.clone();
    let mut callback_intervals = Vec::with_capacity(4096);
    let mut callback_work = Vec::with_capacity(4096);
    let mut last_callback: Option<Instant> = None;
    let mut status_at = Instant::now();
    let mut last_status = None;
    loop {
        let command = if playing {
            match requests.try_recv() {
                Ok(command) => Some(command),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Command::Stop),
            }
        } else {
            match requests.recv_timeout(Duration::from_millis(100)) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => Some(Command::Stop),
            }
        };
        match command {
            Some(Command::Stop) => break,
            Some(Command::Run) => {
                if !playing
                    && let Some(source) = &mut wav
                    && source.position == source.frames
                {
                    source.restart()?;
                }
                playing = !playing;
                deadline = Instant::now();
                last_callback = None;
            }
            Some(Command::Restart) => {
                if let Some(source) = &mut wav {
                    source.restart()?;
                }
                sample = 0;
                deadline = Instant::now();
                last_callback = None;
            }
            None => {}
        }
        if status_at.elapsed() >= Duration::from_millis(100) {
            if let Some(source) = &wav
                && last_status != Some((playing, source.position))
            {
                let state = if source.position == source.frames {
                    "Ended"
                } else if playing {
                    "Playing"
                } else {
                    "Paused"
                };
                if status
                    .try_send(PreviewStatus {
                        playing,
                        label: format!(
                            "{} / {} · {state} · {file_name}",
                            file_clock(source.position),
                            file_clock(source.frames)
                        ),
                    })
                    .is_ok()
                {
                    last_status = Some((playing, source.position));
                }
            }
            status_at = Instant::now();
        }
        if !playing {
            continue;
        }
        for channel in input.iter_mut().chain(&mut output) {
            channel.resize(256, 0.0);
        }
        if let Some(source) = &mut wav {
            let count = source.read_block(&mut input[0])?;
            if count == 0 {
                playing = false;
                continue;
            }
            input[0].truncate(count);
            let (left, right) = input.split_at_mut(1);
            right[0].clear();
            right[0].extend_from_slice(&left[0]);
            for channel in &mut output {
                channel.truncate(count);
            }
        } else {
            let (left, right) = input.split_at_mut(1);
            for (i, (left, right)) in left[0].iter_mut().zip(&mut right[0]).enumerate() {
                let t = (sample + i as u64) as f64 / 48_000.0;
                // Explicit local UI fixture: shaped tones, never speech-quality evidence.
                let envelope = if t % 4.0 < 2.7 {
                    ((t * 2.2).sin().abs() * 0.7 + 0.1) as f32
                } else {
                    0.0001
                };
                *left = (t * std::f64::consts::TAU * 173.0).sin() as f32 * envelope;
                *right = (t * std::f64::consts::TAU * 229.0).sin() as f32 * envelope * 0.8;
            }
        }
        let points: Vec<_> = ids
            .iter()
            .zip(pending)
            .filter_map(|(&id, value)| {
                let edit = value.swap(0, Ordering::AcqRel);
                (edit & PENDING != 0).then(|| {
                    ComWrapper::new(Point {
                        id,
                        value: f64::from_bits(edit & !PENDING),
                    })
                    .to_com_ptr::<IParamValueQueue>()
                    .unwrap()
                })
            })
            .collect();
        let changes = ComWrapper::new(Changes(points))
            .to_com_ptr::<IParameterChanges>()
            .unwrap();
        // SAFETY: this sole processing thread owns all buffers and the retained processor.
        let callback_start = Instant::now();
        let result = unsafe {
            process_audio(
                processor,
                &mut input,
                &mut output,
                ProcessModes_::kRealtime,
                false,
                changes.as_ptr(),
            )
        };
        if callback_work.len() < 4096 {
            callback_work.push(callback_start.elapsed().as_secs_f64() * 1000.0);
            if let Some(last) = last_callback {
                callback_intervals.push(callback_start.duration_since(last).as_secs_f64() * 1000.0);
            }
        }
        last_callback = Some(callback_start);
        if result != kResultOk || output.iter().flatten().any(|x| !x.is_finite()) {
            return Err("Local UI test-signal callback failed".into());
        }
        sample += input[0].len() as u64;
        deadline += if input[0].len() == 256 {
            period
        } else {
            Duration::from_secs_f64(input[0].len() as f64 / 48_000.0)
        };
        if let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(remaining);
        } else {
            deadline = Instant::now();
        } // Never burst callbacks to catch up after a stall.
    }
    if !callback_work.is_empty() {
        callback_work.sort_by(f64::total_cmp);
        callback_intervals.sort_by(f64::total_cmp);
        println!(
            "LOCAL_UI_CALLBACK_OBSERVATION: retained={}, interval_median_ms={:.3}, interval_max_ms={:.3}, work_median_ms={:.3}, work_max_ms={:.3}; software callback, not device deadlines",
            callback_work.len(),
            callback_intervals
                .get(callback_intervals.len() / 2)
                .copied()
                .unwrap_or(0.0),
            callback_intervals.last().copied().unwrap_or(0.0),
            callback_work[callback_work.len() / 2],
            callback_work.last().unwrap()
        );
    }
    Ok(())
}

pub fn run(instance: &Instance, mode: Mode, wav_path: Option<&str>) -> Result<(), String> {
    let preview = mode != Mode::ConsentCheck;
    let wav = wav_path
        .map(|path| WavInput::open(std::path::Path::new(path)))
        .transpose()?;
    let source_frames = wav.as_ref().map_or(0, |source| source.frames);
    let file_name = wav_path
        .and_then(|path| std::path::Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pending = [Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0))];
    // SAFETY: ParameterInfo is the SDK's plain integer/fixed-array output record.
    let mut info: ParameterInfo = unsafe { mem::zeroed() };
    // SAFETY: ParameterInfo is a plain SDK output record, filled below.
    let mut range_info: ParameterInfo = unsafe { mem::zeroed() };
    // SAFETY: these main-thread ABI calls configure this retained instance before processing starts.
    unsafe {
        if instance.controller.getParameterCount() != 2
            || instance.controller.getParameterInfo(0, &mut info) != kResultOk
            || instance.controller.getParameterInfo(1, &mut range_info) != kResultOk
        {
            return Err("Expected the existing bypass parameter".into());
        }
        if preview {
            if instance.controller.getParamNormalized(info.id) != 1.0 {
                return Err("GUI preview requires the plugin's default bypass on".into());
            }
        } else {
            instance.bypass(false);
        }
    }
    let handler = ComWrapper::new(Handler {
        ids: [info.id, range_info.id],
        values: pending.clone(),
    })
    .to_com_ptr::<IComponentHandler>()
    .unwrap();
    let (commands, requests) = mpsc::channel::<Command>();
    let (status_sender, status_receiver) = mpsc::sync_channel::<PreviewStatus>(1);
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
                // Live GUI check: pace callbacks without an audio device. Offline SDK
                // mode propagation is tracked separately in ticket 93.
                processMode: ProcessModes_::kRealtime,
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
        {
            let processor = instance.processor.clone();
            let pending = pending.clone();
            let file_name = file_name.clone();
            worker = Some(std::thread::spawn(move || {
                // SAFETY: this sole processing thread owns all process/start/stop calls.
                unsafe {
                    if processor.setProcessing(1) != kResultOk {
                        let _ = reports.send(Err("Cannot start processing".into()));
                        return;
                    }
                }
                if preview {
                    if let Err(error) = live_preview(
                        &processor,
                        [info.id, range_info.id],
                        &pending,
                        &requests,
                        mode == Mode::GuiPreviewLive,
                        PreviewInput {
                            wav,
                            status: status_sender,
                            file_name,
                        },
                    ) {
                        let _ = reports.send(Err(error));
                    }
                } else {
                    let _ = reports.send(render(
                        &processor,
                        [info.id, range_info.id],
                        &pending,
                        false,
                    ));
                    while let Ok(command) = requests.recv() {
                        match command {
                            Command::Stop => break,
                            Command::Restart => continue,
                            Command::Run => {}
                        }
                        let _ = reports.send(render(
                            &processor,
                            [info.id, range_info.id],
                            &pending,
                            true,
                        ));
                    }
                }
                // SAFETY: no process call remains in flight on this sole processing thread.
                unsafe {
                    assert_eq!(processor.setProcessing(0), kResultOk);
                }
            }));
            if !preview {
                let baseline = results
                    .recv_timeout(Duration::from_secs(10))
                    .map_err(|error| error.to_string())??;
                println!("NATIVE_UNARMED_BASELINE: {baseline:?}");
            }
        }
        window = Some(Window::new(!preview)?);
        let parent = window.as_ref().unwrap();
        if mode == Mode::GuiPreviewWav {
            parent.configure_wav(&format!(
                "00:00.0 / {} · Paused · {file_name}",
                file_clock(source_frames)
            ))?;
        }
        if preview {
            if mode == Mode::GuiPreviewWav {
                parent.title(&format!("Smart Gate — WAV preview · {file_name}"));
            } else {
                parent.title("CleanSlate Smart Gate — Preview · local test signal");
            }
        }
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
            let mut size = ViewRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if editor.getSize(&mut size) != kResultOk {
                return Err("Cannot read real editor size".into());
            }
            if mode == Mode::GuiPreviewReopenCheck || mode == Mode::ConsentCheck {
                let mut minimum = ViewRect {
                    left: 0,
                    top: 0,
                    right: 100,
                    bottom: 100,
                };
                if editor.checkSizeConstraint(&mut minimum) != kResultOk
                    || minimum.right - minimum.left != 640
                    || minimum.bottom - minimum.top != 440
                {
                    return Err(
                        "Attached editor failed below-minimum 100x100 -> 640x440 constraint check"
                            .into(),
                    );
                }
                println!("NATIVE_MINIMUM_ADJUSTED: 100x100 -> 640x440");
            }
            if mode == Mode::GuiPreviewScale150 {
                let scale = editor
                    .cast::<IPlugViewContentScaleSupport>()
                    .ok_or("Native view has no content-scale interface")?;
                if scale.setContentScaleFactor(1.5) != kResultOk {
                    return Err("Native view rejected 150% content scale".into());
                }
                size.right = 640;
                size.bottom = 440;
                if editor.checkSizeConstraint(&mut size) != kResultOk {
                    return Err("Cannot constrain scaled editor".into());
                }
                println!(
                    "NATIVE_HOST_SCALE_150: accepted physical bounds {}x{}; inspect editor logical/physical callback",
                    size.right, size.bottom
                );
            }
            if mode == Mode::GuiPreviewCompact {
                size.right = size.left + 640;
                size.bottom = size.top + 440;
                if editor.checkSizeConstraint(&mut size) != kResultOk
                    || size.right - size.left != 640
                    || size.bottom - size.top != 440
                {
                    return Err("Real editor does not accept 640x440 compact preview".into());
                }
            }
            if !native_editor::resize(
                parent.handle() as usize,
                size.right - size.left,
                size.bottom - size.top,
            ) || editor.onSize(&mut size) != kResultOk
            {
                return Err("Cannot size the host to the real editor".into());
            }
        }
        attached = true;
        if mode == Mode::GuiPreviewWav {
            println!(
                "WAV_PREVIEW_READY: read-only {file_name}; PAUSED; mono duplicated to host stereo; waveform/meters only, no audio device/output. Play/Pause and Start over are host-only controls; default bypass/unarmed preserved."
            );
        } else if preview {
            println!(
                "GUI_PREVIEW_READY: default bypass on, unarmed; LOCAL UI TEST SIGNAL via realtime callback, no audio device, not speech qualification. Start/stop with host button."
            );
        } else {
            println!(
                "NATIVE_EDITOR_READY: processing started; click the real Arm button, then Run armed ABI check. No audio device is opened."
            );
        }
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut busy = false;
        let mut passed = false;
        let check_started = Instant::now();
        let mut check_phase = 0;
        while preview || Instant::now() < deadline {
            if mode == Mode::GuiPreviewReopenCheck
                && check_started.elapsed().as_secs_f32() > (check_phase + 1) as f32 * 0.6
            {
                let editor = view.as_ref().unwrap();
                // SAFETY: this host owns and retains the view, frame and parent for all calls.
                unsafe {
                    if check_phase < 2 {
                        let (width, height) = if check_phase == 0 {
                            (640, 440)
                        } else {
                            (1280, 760)
                        };
                        let mut bounds = ViewRect {
                            left: 0,
                            top: 0,
                            right: width,
                            bottom: height,
                        };
                        if editor.checkSizeConstraint(&mut bounds) != kResultOk
                            || bounds.right != width
                            || bounds.bottom != height
                            || !native_editor::resize(parent.handle() as usize, width, height)
                            || editor.onSize(&mut bounds) != kResultOk
                        {
                            return Err("Native resize lifecycle check failed".into());
                        }
                    } else if check_phase == 2 {
                        if editor.removed() != kResultOk {
                            return Err("Cannot close editor for reopen check".into());
                        }
                        attached = false;
                        if editor.attached(parent.handle(), c"HWND".as_ptr()) != kResultOk {
                            return Err("Cannot reopen editor".into());
                        }
                        attached = true;
                        let mut bounds: ViewRect = mem::zeroed();
                        if editor.getSize(&mut bounds) != kResultOk
                            || bounds.right - bounds.left != 1280
                            || bounds.bottom - bounds.top != 760
                        {
                            return Err("Reopen lost accepted editor dimensions".into());
                        }
                        println!("NATIVE_REOPEN_ACCEPTED: 1280x760, same instance");
                    } else {
                        break;
                    }
                }
                check_phase += 1;
            }
            match parent.pump() {
                Some(Action::Close) => break,
                Some(Action::Resize(width, height)) if width > 0 && height > 0 => {
                    let mut size = ViewRect {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    };
                    let editor = view.as_ref().unwrap();
                    // SAFETY: retained editor and stack-owned bounds are valid synchronously.
                    unsafe {
                        if editor.checkSizeConstraint(&mut size) != kResultOk
                            || editor.onSize(&mut size) != kResultOk
                        {
                            return Err("Host resize negotiation failed".into());
                        }
                    }
                    if size.right != width || size.bottom != height {
                        native_editor::resize(parent.handle() as usize, size.right, size.bottom);
                    }
                    native_editor::layout_footer(parent.handle() as usize, size.bottom);
                    println!("NATIVE_RESIZE_ACCEPTED: {}x{}", size.right, size.bottom);
                }
                Some(Action::Run) if preview => {
                    commands.send(Command::Run).map_err(|e| e.to_string())?;
                    println!("PREVIEW_PLAY_PAUSE_REQUESTED");
                }
                Some(Action::Run) if !preview && !busy => {
                    commands
                        .send(Command::Run)
                        .map_err(|error| error.to_string())?;
                    busy = true;
                }
                Some(Action::Restart) if mode == Mode::GuiPreviewWav => {
                    commands.send(Command::Restart).map_err(|e| e.to_string())?;
                }
                _ => {}
            }
            if preview {
                while let Ok(status) = status_receiver.try_recv() {
                    parent.wav_status(status.playing, &status.label);
                }
                if let Ok(Err(error)) = results.try_recv() {
                    return Err(error);
                }
            } else {
                match results.try_recv() {
                    Ok(Ok(report)) => {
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
            parent.wait_for_events()?;
        }
        if preview || passed {
            Ok(())
        } else {
            Err("No qualified real-editor armed render completed before close/timeout".into())
        }
    })();
    let _ = commands.send(Command::Stop);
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
