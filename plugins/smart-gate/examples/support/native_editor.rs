//! A host-owned Windows parent and render-request button. This never changes consent.
// Layouts/signatures checked against Microsoft's Windows SDK 10.0.22621.0
// WinUser.h (WNDCLASSW, MSG, RECT) and libloaderapi.h. No DPI override is made.
use std::{ffi::c_void, mem, ptr};

type Handle = *mut c_void;
const RUN: u32 = 0x8001;
const CLOSE: u32 = 0x8002;
const RESIZE: u32 = 0x8003;
const RESTART: u32 = 0x8004;
const STYLE: u32 = 0x00cf0000;

#[repr(C)]
struct WindowClass {
    style: u32,
    procedure: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
struct Message {
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
}
#[repr(C)]
struct DrawItem {
    control_type: u32,
    control_id: u32,
    item_id: u32,
    action: u32,
    state: u32,
    window: Handle,
    dc: Handle,
    rect: Rect,
    data: usize,
}
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(mem::size_of::<WindowClass>() == 72);
    assert!(mem::size_of::<Message>() == 48);
    assert!(mem::size_of::<Rect>() == 16);
};
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn UnregisterClassW(name: *const u16, instance: Handle) -> i32;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        data: Handle,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    fn PostMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
    fn DestroyWindow(window: Handle) -> i32;
    fn ShowWindow(window: Handle, command: i32) -> i32;
    fn PeekMessageW(
        message: *mut Message,
        window: Handle,
        first: u32,
        last: u32,
        remove: u32,
    ) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex: u32) -> i32;
    fn SetWindowPos(
        window: Handle,
        after: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn GetDlgItem(parent: Handle, id: i32) -> Handle;
    fn SetWindowTextW(window: Handle, text: *const u16) -> i32;
    fn GetWindowTextW(window: Handle, text: *mut u16, capacity: i32) -> i32;
    fn GetClientRect(window: Handle, rect: *mut Rect) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn FrameRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    fn MsgWaitForMultipleObjectsEx(
        count: u32,
        handles: *const Handle,
        milliseconds: u32,
        wake_mask: u32,
        flags: u32,
    ) -> u32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateSolidBrush(color: u32) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

unsafe extern "system" fn procedure(
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    // SAFETY: Windows supplies a live HWND; forwarding/posting does not retain borrowed data.
    unsafe {
        if message == 0x10 {
            PostMessageW(window, CLOSE, 0, 0);
            return 0;
        }
        if message == 0x2b && lparam != 0 {
            let item = &mut *(lparam as *mut DrawItem);
            let brush = CreateSolidBrush(if item.state & 1 != 0 {
                0x39312b
            } else {
                0x302a24
            });
            FillRect(item.dc, &item.rect, brush);
            DeleteObject(brush);
            let edge = CreateSolidBrush(if item.state & 0x10 != 0 {
                0xbed74e
            } else {
                0x51483f
            });
            FrameRect(item.dc, &item.rect, edge);
            DeleteObject(edge);
            SetBkMode(item.dc, 1);
            SetTextColor(item.dc, 0xebe7e4);
            let mut label = [0_u16; 512];
            GetWindowTextW(item.window, label.as_mut_ptr(), label.len() as i32);
            DrawTextW(
                item.dc,
                label.as_ptr(),
                -1,
                &mut item.rect,
                if item.control_id == 1003 {
                    0x8024
                } else {
                    0x25
                },
            );
            return 1;
        }
        if message == 0x111 && wparam & 0xffff == 1001 {
            PostMessageW(window, RUN, 0, 0);
            return 0;
        }
        if message == 0x111 && wparam & 0xffff == 1002 {
            PostMessageW(window, RESTART, 0, 0);
            return 0;
        }
        if message == 5 && wparam != 1 {
            PostMessageW(window, RESIZE, 0, lparam);
        }
        if message == 0x24 && lparam != 0 {
            let mut rect = Rect {
                right: 640,
                bottom: 440 + 48,
                ..Rect::default()
            };
            if AdjustWindowRectEx(&mut rect, STYLE, 0, 0) != 0 {
                let info = lparam as *mut [[i32; 2]; 5];
                (*info)[3] = [rect.right - rect.left, rect.bottom - rect.top];
                return 0;
            }
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

pub enum Action {
    Run,
    Close,
    Resize(i32, i32),
    Restart,
}
pub struct Window {
    handle: Handle,
    instance: Handle,
    class: Vec<u16>,
}

impl Window {
    pub fn new(render_button: bool) -> Result<Self, String> {
        // SAFETY: all UTF-16 strings and class storage outlive their corresponding API calls.
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let class = wide(&format!("CleanSlateGateNativeCheck{}", std::process::id()));
            let background = CreateSolidBrush(0x24201b);
            if background.is_null() {
                return Err("Cannot create preview background brush".into());
            }
            let definition = WindowClass {
                style: 0,
                procedure,
                class_extra: 0,
                window_extra: 0,
                instance,
                icon: ptr::null_mut(),
                cursor: ptr::null_mut(),
                background,
                menu: ptr::null(),
                name: class.as_ptr(),
            };
            if RegisterClassW(&definition) == 0 {
                DeleteObject(background);
                return Err("Cannot register native check window".into());
            }
            let handle = CreateWindowExW(
                // Keep this bounded engineering check visible over other host windows.
                if render_button { 0x00000008 } else { 0 },
                class.as_ptr(),
                wide(if render_button {
                    "CleanSlate Gate — engineering VST3 consent check"
                } else {
                    "CleanSlate Smart Gate — GUI preview"
                })
                .as_ptr(),
                STYLE,
                100,
                100,
                660,
                540,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null_mut(),
            );
            if handle.is_null() {
                UnregisterClassW(class.as_ptr(), instance);
                return Err("Cannot create native check window".into());
            }
            let button = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(if render_button {
                    "Run armed ABI check"
                } else {
                    "Start / stop local test signal"
                })
                .as_ptr(),
                if render_button {
                    0x50010000
                } else {
                    0x5001000b
                },
                16,
                448,
                250,
                28,
                handle,
                1001_usize as Handle,
                instance,
                ptr::null_mut(),
            );
            let window = Self {
                handle,
                instance,
                class,
            };
            if button.is_null() || !resize(handle as usize, 1000, 620) {
                return Err("Cannot prepare native render button".into());
            }
            ShowWindow(handle, 5);
            Ok(window)
        }
    }
    pub fn handle(&self) -> Handle {
        self.handle
    }
    pub fn wait_for_events(&self) -> Result<(), String> {
        // SAFETY: no handles are supplied; QS_ALLINPUT/MWMO_INPUTAVAILABLE wake on
        // queued GUI work. The 50 ms bound also services worker results/deadlines.
        let result = unsafe { MsgWaitForMultipleObjectsEx(0, ptr::null(), 50, 0x04ff, 0x0004) };
        if result == u32::MAX {
            Err(format!(
                "Native event wait failed: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    }
    pub fn title(&self, title: &str) {
        // SAFETY: HWND and null-terminated text are valid for the synchronous call.
        unsafe {
            SetWindowTextW(self.handle, wide(title).as_ptr());
        }
    }
    pub fn configure_wav(&self, label: &str) -> Result<(), String> {
        // SAFETY: all children belong to this retained parent on its owning thread.
        unsafe {
            SetWindowTextW(GetDlgItem(self.handle, 1001), wide("Play").as_ptr());
            for (id, class, text, style) in [
                (1002, "BUTTON", "Start over", 0x5001000b),
                (1003, "STATIC", label, 0x5000000d),
            ] {
                if CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(text).as_ptr(),
                    style,
                    0,
                    0,
                    100,
                    28,
                    self.handle,
                    id as usize as Handle,
                    self.instance,
                    ptr::null_mut(),
                )
                .is_null()
                {
                    return Err("Cannot create WAV preview transport".into());
                }
            }
        }
        layout_footer(self.handle as usize, 620);
        Ok(())
    }
    pub fn wav_status(&self, playing: bool, label: &str) {
        // SAFETY: only this host's live child controls are updated synchronously.
        unsafe {
            SetWindowTextW(
                GetDlgItem(self.handle, 1001),
                wide(if playing { "Pause" } else { "Play" }).as_ptr(),
            );
            SetWindowTextW(GetDlgItem(self.handle, 1003), wide(label).as_ptr());
        }
    }
    pub fn pump(&self) -> Option<Action> {
        // SAFETY: message storage is initialized and used only by its owning GUI thread.
        unsafe {
            let mut message: Message = mem::zeroed();
            let mut resized = None;
            while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, 1) != 0 {
                if message.message == CLOSE || message.message == 0x12 {
                    return Some(Action::Close);
                }
                if message.message == RUN {
                    return Some(Action::Run);
                }
                if message.message == RESTART {
                    return Some(Action::Restart);
                }
                if message.message == RESIZE {
                    resized = Some(Action::Resize(
                        (message.lparam & 0xffff) as i32,
                        ((message.lparam >> 16) & 0xffff) as i32 - 48,
                    ));
                    continue;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            resized
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the editor must be detached before this host-owned parent is destroyed.
        unsafe {
            DestroyWindow(self.handle);
            UnregisterClassW(self.class.as_ptr(), self.instance);
        }
    }
}

pub fn resize(parent: usize, width: i32, height: i32) -> bool {
    if !(1..=32767).contains(&width) || !(1..=32719).contains(&height) {
        return false;
    }
    // SAFETY: caller retains the live host-owned parent for the complete editor lifetime.
    unsafe {
        let mut rect = Rect {
            right: width,
            bottom: height + 48,
            ..Rect::default()
        };
        AdjustWindowRectEx(&mut rect, STYLE, 0, 0) != 0
            && SetWindowPos(
                parent as Handle,
                ptr::null_mut(),
                0,
                0,
                rect.right - rect.left,
                rect.bottom - rect.top,
                0x16,
            ) != 0
            && SetWindowPos(
                GetDlgItem(parent as Handle, 1001),
                ptr::null_mut(),
                16,
                height + 8,
                250,
                28,
                0x14,
            ) != 0
    }
}

pub fn layout_footer(parent: usize, height: i32) {
    // SAFETY: caller owns the live parent and its footer child.
    unsafe {
        let wav = !GetDlgItem(parent as Handle, 1002).is_null();
        SetWindowPos(
            GetDlgItem(parent as Handle, 1001),
            ptr::null_mut(),
            16,
            height + 8,
            if wav { 140 } else { 250 },
            28,
            0x14,
        );
        if wav {
            let mut bounds = Rect::default();
            GetClientRect(parent as Handle, &mut bounds);
            SetWindowPos(
                GetDlgItem(parent as Handle, 1002),
                ptr::null_mut(),
                168,
                height + 8,
                100,
                28,
                0x14,
            );
            SetWindowPos(
                GetDlgItem(parent as Handle, 1003),
                ptr::null_mut(),
                280,
                height + 8,
                (bounds.right - 296).max(100),
                28,
                0x14,
            );
        }
    }
}
