mod panel;
mod startup;

use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::ptr::{null, null_mut};

use vietkey_hmd::vietnamese::{Edit, Method, Placement, WORD_CAPACITY, Word};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const NAME: *const u16 = w!("VietKey HMD");
const CLASS: *const u16 = w!("VietKeyHmd.Settings");
const SETTINGS_KEY: *const u16 = w!("Software\\VietKey HMD");
const TRAY_EVENT: u32 = WM_APP + 1;
const SHOW_PANEL: u32 = WM_APP + 2;
const INJECTED_BY_VIETKEY: usize = 0x564B484D;
const HOTKEY_ID: i32 = 1;
const TRAY_ID: u32 = 1;
const TRAY_RETRY_TIMER: usize = 1;
const TRAY_KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const SHOW: usize = 100;
const EXIT: usize = 101;
const MODE: usize = 102;

#[derive(Clone, Copy)]
struct Settings {
    enabled: bool,
    method: Method,
    placement: Placement,
    pinned: bool,
}

impl Settings {
    fn load() -> Self {
        let mut bits = 0u32;
        let mut size = size_of::<u32>() as u32;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                SETTINGS_KEY,
                w!("Preferences"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut bits as *mut u32).cast(),
                &mut size,
            );
        }
        Self {
            enabled: bits & 1 == 0,
            method: if bits & 2 == 0 {
                Method::Telex
            } else {
                Method::Vni
            },
            placement: if bits & 4 == 0 {
                Placement::Classic
            } else {
                Placement::Modern
            },
            pinned: bits & 8 != 0,
        }
    }

    fn save(self) -> bool {
        let bits = u32::from(!self.enabled)
            | (u32::from(self.method == Method::Vni) << 1)
            | (u32::from(self.placement == Placement::Modern) << 2)
            | (u32::from(self.pinned) << 3);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                SETTINGS_KEY,
                w!("Preferences"),
                REG_DWORD,
                (&bits as *const u32).cast(),
                size_of::<u32>() as u32,
            ) == ERROR_SUCCESS
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Target {
    window: HWND,
    focus: HWND,
    thread: u32,
    layout: HKL,
}

impl Target {
    fn current() -> Option<Self> {
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return None;
            }
            let thread = GetWindowThreadProcessId(window, null_mut());
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if thread == 0
                || GetGUIThreadInfo(thread, &mut info) == 0
                || info.flags & (GUI_INMENUMODE | GUI_SYSTEMMENUMODE | GUI_POPUPMENUMODE) != 0
            {
                return None;
            }
            Some(Self {
                window,
                focus: info.hwndFocus,
                thread,
                layout: GetKeyboardLayout(thread),
            })
        }
    }

    fn password_field(self) -> bool {
        unsafe {
            if self.focus.is_null()
                || GetWindowLongPtrW(self.focus, GWL_STYLE) & ES_PASSWORD as isize == 0
            {
                return false;
            }
            let mut class = [0u16; 24];
            let len = GetClassNameW(self.focus, class.as_mut_ptr(), class.len() as i32);
            len == 4
                && class[..4]
                    .iter()
                    .copied()
                    .zip(*b"edit")
                    .all(|(actual, expected)| {
                        u8::try_from(actual).is_ok_and(|byte| byte.eq_ignore_ascii_case(&expected))
                    })
        }
    }
}

struct InputState {
    word: Word,
    target: Target,
    dead_key: bool,
    caps_lock: bool,
    caps_down: bool,
    suppressed: [bool; 256],
}

impl InputState {
    fn new() -> Self {
        Self {
            word: Word::default(),
            target: Target::default(),
            dead_key: false,
            caps_lock: unsafe { GetKeyState(VK_CAPITAL as i32) & 1 != 0 },
            caps_down: false,
            suppressed: [false; 256],
        }
    }

    fn clear(&mut self) {
        self.word.clear();
        self.dead_key = false;
    }
}

#[derive(Default)]
struct Tray {
    added: bool,
    version_4: bool,
    vi: HICON,
    en: HICON,
    taskbar_created: u32,
}

thread_local! {
    static SETTINGS: Cell<Settings> = Cell::new(Settings::load());
    static INPUT_STATE: RefCell<InputState> = RefCell::new(InputState::new());
    static TRAY: RefCell<Tray> = RefCell::new(Tray::default());
    static TRAY_RETRIES: Cell<u8> = const { Cell::new(0) };
    static HOTKEY_AVAILABLE: Cell<bool> = const { Cell::new(false) };
}

fn is_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

fn ascii_key(event: &KBDLLHOOKSTRUCT, state: &mut InputState) -> Option<u8> {
    let mut keyboard = [0u8; 256];
    for key in [VK_SHIFT, VK_LSHIFT, VK_RSHIFT] {
        keyboard[key as usize] = if is_down(key) { 0x80 } else { 0 };
    }
    keyboard[VK_CAPITAL as usize] = u8::from(state.caps_lock);
    keyboard[VK_NUMLOCK as usize] = 1;
    let mut unicode = [0u16; 4];
    // Flag 4 inspects the layout without changing Windows' dead-key state.
    let count = unsafe {
        ToUnicodeEx(
            event.vkCode,
            event.scanCode,
            keyboard.as_ptr(),
            unicode.as_mut_ptr(),
            unicode.len() as i32,
            4,
            state.target.layout,
        )
    };
    if count == 0 {
        return None;
    }
    if count < 0 || state.dead_key {
        state.word.clear();
        state.dead_key = count < 0;
        return None;
    }
    if count != 1 {
        return None;
    }
    u8::try_from(unicode[0]).ok().filter(u8::is_ascii)
}

fn replacement(edit: Edit<'_>, target: Target) -> bool {
    let mut inputs = [INPUT::default(); WORD_CAPACITY * 4];
    let mut count = 0;
    let mut push = |vk, scan, flags| {
        for edge in [0, KEYEVENTF_KEYUP] {
            inputs[count] = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: scan,
                        dwFlags: flags | edge,
                        time: 0,
                        dwExtraInfo: INJECTED_BY_VIETKEY,
                    },
                },
            };
            count += 1;
        }
    };
    for _ in 0..edit.erase {
        push(VK_BACK, 0, 0);
    }
    for &glyph in edit.insert {
        push(0, glyph, KEYEVENTF_UNICODE);
    }
    if Target::current() != Some(target) {
        return false;
    }
    unsafe { SendInput(count as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) == count as u32 }
}

fn process_key(event: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    let vk = event.vkCode as u16;
    if !down {
        return INPUT_STATE.with_borrow_mut(|state| {
            if vk == VK_CAPITAL {
                state.caps_down = false;
            }
            std::mem::take(&mut state.suppressed[vk as usize])
        });
    }
    if vk == VK_CAPITAL {
        INPUT_STATE.with_borrow_mut(|state| {
            if !state.caps_down {
                state.caps_lock = !state.caps_lock;
            }
            state.caps_down = true;
        });
        return false;
    }
    if matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    ) {
        return false;
    }

    let settings = SETTINGS.get();
    if !settings.enabled {
        return false;
    }
    let pending = INPUT_STATE.with_borrow_mut(|state| {
        if event.flags & (LLKHF_ALTDOWN | LLKHF_LOWER_IL_INJECTED) != 0
            || is_down(VK_CONTROL)
            || is_down(VK_MENU)
            || is_down(VK_LWIN)
            || is_down(VK_RWIN)
        {
            state.clear();
            return None;
        }
        let Some(target) = Target::current() else {
            state.clear();
            return None;
        };
        if state.target != target {
            state.clear();
            state.target = target;
        }
        if target.password_field() {
            state.clear();
            return None;
        }

        let original = state.word;
        if vk == VK_BACK {
            state.dead_key = false;
            if !state.word.backspace(settings.placement) {
                return None;
            }
            let before = original.render(settings.placement);
            let after = state.word.render(settings.placement);
            return (!before.equals_after_backspace(&after)).then_some((before, after, target));
        }
        let Some(key) = ascii_key(event, state) else {
            state.word.clear();
            return None;
        };
        if !state.word.key(key, settings.method) || original.is_empty() {
            return None;
        }
        let before = original.render(settings.placement);
        let after = state.word.render(settings.placement);
        (!before.equals_after_key(&after, key)).then_some((before, after, target))
    });

    let suppressed = pending.is_some_and(|(before, after, target)| {
        let sent = replacement(before.edit_to(&after), target);
        if !sent {
            INPUT_STATE.with_borrow_mut(InputState::clear);
        }
        sent
    });
    INPUT_STATE.with_borrow_mut(|state| state.suppressed[vk as usize] = suppressed);
    suppressed
}

unsafe extern "system" fn keyboard_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(
            message as u32,
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP
        )
    {
        let event = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != INJECTED_BY_VIETKEY
            && event.vkCode < 256
            && process_key(event, event.flags & LLKHF_UP == 0)
        {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(
            message as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        INPUT_STATE.with_borrow_mut(InputState::clear);
    }
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

fn tray_icon(vi: bool) -> HICON {
    const WIDTH: usize = 16;
    const HEIGHT: usize = 16;
    let mut dib = [0u32; 10 + WIDTH * HEIGHT + HEIGHT];
    dib[..6].copy_from_slice(&[40, WIDTH as u32, (2 * HEIGHT) as u32, 0x0020_0001, 0, 0]);
    let letter: [&[u8; 8]; 8] = if vi {
        [
            b"##    ##",
            b"##    ##",
            b"##    ##",
            b" ##  ## ",
            b" ##  ## ",
            b"  ####  ",
            b"  ####  ",
            b"   ##   ",
        ]
    } else {
        [
            b" ###### ",
            b" ##     ",
            b" ##     ",
            b" #####  ",
            b" ##     ",
            b" ##     ",
            b" ##     ",
            b" ###### ",
        ]
    };
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let corner = x.min(15 - x) + y.min(15 - y);
            if corner < 3 {
                let mask = 10 + WIDTH * HEIGHT + (15 - y);
                dib[mask] |= 1 << ((x / 8) * 8 + 7 - x % 8);
                continue;
            }
            let ink = (4..12).contains(&x) && (4..12).contains(&y) && letter[y - 4][x - 4] == b'#';
            dib[10 + (15 - y) * WIDTH + x] = match (vi, ink) {
                (true, true) => 0xffffffff,
                (false, true) => 0xffe8edf5,
                (true, false) => 0xff3d8ef5,
                (false, false) => 0xff4a5568,
            };
        }
    }
    unsafe {
        CreateIconFromResourceEx(
            dib.as_ptr().cast(),
            size_of_val(&dib) as u32,
            1,
            0x0003_0000,
            16,
            16,
            0,
        )
    }
}

fn tray_update(hwnd: HWND, add: bool) {
    let settings = SETTINGS.get();
    TRAY.with_borrow_mut(|tray| unsafe {
        let icon = if settings.enabled { tray.vi } else { tray.en };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ID,
            hIcon: icon,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: TRAY_EVENT,
            ..Default::default()
        };
        let tip = match (settings.enabled, settings.method) {
            (true, Method::Telex) => "VietKey HMD · Tiếng Việt (Telex)",
            (true, Method::Vni) => "VietKey HMD · Tiếng Việt (VNI)",
            (false, _) => "VietKey HMD · Tiếng Anh",
        };
        for (slot, ch) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *slot = ch;
        }
        if add || !tray.added {
            tray.added = Shell_NotifyIconW(NIM_ADD, &data) != 0;
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            tray.version_4 = tray.added && Shell_NotifyIconW(NIM_SETVERSION, &data) != 0;
        } else {
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    });
}

fn apply_settings(hwnd: HWND, update: impl FnOnce(&mut Settings)) {
    let mut settings = SETTINGS.get();
    update(&mut settings);
    SETTINGS.set(settings);
    INPUT_STATE.with_borrow_mut(InputState::clear);
    let saved = settings.save();
    tray_update(hwnd, false);
    panel::refresh(hwnd, saved);
}

fn toggle(hwnd: HWND) {
    apply_settings(hwnd, |settings| settings.enabled = !settings.enabled);
}

fn show_panel(hwnd: HWND) {
    panel::refresh_startup(hwnd);
    unsafe {
        ShowWindow(
            hwnd,
            if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(hwnd);
    }
}

fn tray_menu(hwnd: HWND, point: POINT) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, SHOW, w!("Mở cài đặt"));
        let mode = if SETTINGS.get().enabled {
            w!("Chuyển sang tiếng Anh")
        } else {
            w!("Bật tiếng Việt")
        };
        AppendMenuW(menu, MF_STRING, MODE, mode);
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, EXIT, w!("Thoát VietKey HMD"));
        SetForegroundWindow(hwnd);
        let action = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        ) as usize;
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match action {
            SHOW => show_panel(hwnd),
            MODE => toggle(hwnd),
            EXIT => {
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        SHOW_PANEL => show_panel(hwnd),
        WM_HOTKEY if wparam == HOTKEY_ID as usize => toggle(hwnd),
        WM_TIMER if wparam == TRAY_RETRY_TIMER => {
            tray_update(hwnd, false);
            let attempts = TRAY_RETRIES.get() + 1;
            TRAY_RETRIES.set(attempts);
            if attempts == 15 || TRAY.with_borrow(|tray| tray.added) {
                unsafe {
                    KillTimer(hwnd, TRAY_RETRY_TIMER);
                }
            }
        }
        TRAY_EVENT => {
            let notification = lparam as u16 as u32;
            let v4 = TRAY.with_borrow(|tray| tray.version_4);
            match notification {
                NIN_SELECT | TRAY_KEY_SELECT if v4 => show_panel(hwnd),
                WM_LBUTTONUP if !v4 => show_panel(hwnd),
                WM_CONTEXTMENU | WM_RBUTTONUP => {
                    let mut point = POINT {
                        x: wparam as i16 as i32,
                        y: (wparam >> 16) as i16 as i32,
                    };
                    if !v4 || notification == WM_RBUTTONUP {
                        unsafe {
                            GetCursorPos(&mut point);
                        }
                    }
                    tray_menu(hwnd, point);
                }
                _ => {}
            }
        }
        WM_CLOSE => unsafe {
            if TRAY.with_borrow(|tray| tray.added) {
                ShowWindow(hwnd, SW_HIDE);
            } else {
                DestroyWindow(hwnd);
            }
        },
        WM_DESTROY => unsafe {
            KillTimer(hwnd, TRAY_RETRY_TIMER);
            let data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ID,
                ..Default::default()
            };
            Shell_NotifyIconW(NIM_DELETE, &data);
            UnregisterHotKey(hwnd, HOTKEY_ID);
            PostQuitMessage(0);
        },
        _ => {
            if message != 0 && message == TRAY.with_borrow(|tray| tray.taskbar_created) {
                tray_update(hwnd, true);
            } else if let Some(result) = panel::message(hwnd, message, wparam, lparam) {
                return result;
            } else {
                return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
            }
        }
    }
    0
}

pub fn run() {
    let background = std::env::args_os()
        .skip(1)
        .any(|arg| arg == startup::BACKGROUND_ARG);
    unsafe {
        let mutex = CreateMutexW(
            null(),
            0,
            w!("Local\\VietKeyHmd-3242ABEB-561F-4BC7-AC51-C406371AB514"),
        );
        if mutex.is_null() {
            MessageBoxW(
                null_mut(),
                w!("Không thể khởi động VietKey HMD."),
                NAME,
                MB_OK | MB_ICONERROR,
            );
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = FindWindowW(CLASS, null());
            if !background && !existing.is_null() {
                PostMessageW(existing, SHOW_PANEL, 0, 0);
            }
            CloseHandle(mutex);
            return;
        }

        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let vi = tray_icon(true);
        let en = tray_icon(false);
        TRAY.replace(Tray {
            vi,
            en,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            ..Tray::default()
        });
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: vi,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = panel::create(instance);
        if hwnd.is_null() {
            MessageBoxW(
                null_mut(),
                w!("Không thể mở cửa sổ cài đặt."),
                NAME,
                MB_OK | MB_ICONERROR,
            );
            CloseHandle(mutex);
            return;
        }
        // Initialize thread-local state before either hook begins receiving events.
        INPUT_STATE.with(|_| {});
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), instance, 0);
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), instance, 0);
        if keyboard.is_null() || mouse.is_null() {
            MessageBoxW(
                hwnd,
                w!("Không thể kết nối bộ gõ với bàn phím hoặc chuột."),
                NAME,
                MB_OK | MB_ICONERROR,
            );
            DestroyWindow(hwnd);
        } else {
            HOTKEY_AVAILABLE.set(
                RegisterHotKey(
                    hwnd,
                    HOTKEY_ID,
                    MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                    VK_F8 as u32,
                ) != 0,
            );
            tray_update(hwnd, true);
            if !TRAY.with_borrow(|tray| tray.added) {
                SetTimer(hwnd, TRAY_RETRY_TIMER, 2_000, None);
            }
            if !background {
                show_panel(hwnd);
            }
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            let close_shortcut = message.message == WM_SYSKEYDOWN
                && message.wParam == VK_F4 as usize
                && message.lParam & (1 << 29) != 0;
            if close_shortcut {
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
            } else if IsDialogMessageW(hwnd, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if !mouse.is_null() {
            UnhookWindowsHookEx(mouse);
        }
        if !keyboard.is_null() {
            UnhookWindowsHookEx(keyboard);
        }
        if !vi.is_null() {
            DestroyIcon(vi);
        }
        if !en.is_null() {
            DestroyIcon(en);
        }
        CloseHandle(mutex);
    }
}
