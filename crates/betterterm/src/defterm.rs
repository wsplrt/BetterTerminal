//! BetterTerminal as Windows' default terminal (Windows 11 22H2 and later).
//!
//! A console program started without a terminal makes Windows look at `HKCU\Console\%%Startup`.
//! `DelegationConsole` names the console server that takes over (Windows Terminal's OpenConsole, which
//! ships with Windows 11) and `DelegationTerminal` the window that shows it. OpenConsole creates that
//! class over COM and calls `ITerminalHandoff3::EstablishPtyHandoff`, handing the program's console over
//! as pipes. We register ourselves as that class and open a window on the pipes.
//!
//! The setting is per-user and reversible: turning it off puts the keys back to Windows' "let Windows
//! decide" value and removes our class. Elevated launches and `conhost -ForceV1` bypass the handoff by
//! design (the elevated console is started by conhost itself), so the UI does not promise them.

use gpui_kit::App;

use futures::channel::mpsc::UnboundedSender;

#[cfg(windows)]
use gpui_kit::*;

/// Our handoff class. Never change it: Windows stores it in the registry.
#[cfg(windows)]
const TERMINAL_CLSID: &str = "{6B2E9C41-7A5D-4F83-B1D6-2A9C5E8F47B0}";
#[cfg(windows)]
const TERMINAL_GUID: u128 = 0x6B2E9C41_7A5D_4F83_B1D6_2A9C5E8F47B0;

/// Windows Terminal's console server (OpenConsole), which hands consoles to terminals.
#[cfg(windows)]
const CONSOLE_CLSID: &str = "{2EACA947-7F5F-4CFA-BA87-8F7FBEEFBE69}";

/// "Let Windows decide", what the Windows settings write when nothing is chosen.
#[cfg(windows)]
const UNDECIDED: &str = "{00000000-0000-0000-0000-000000000000}";

/// What the settings page and the command palette show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// Windows 11 22H2 or later, whose console host supports delegation.
    pub supported: bool,
    /// Our class is the configured terminal.
    pub enabled: bool,
}

/// The current state, read from the registry.
pub fn status() -> Status {
    #[cfg(windows)]
    {
        Status { supported: registry::supported(), enabled: registry::is_enabled() }
    }
    #[cfg(not(windows))]
    {
        Status { supported: false, enabled: false }
    }
}

/// Makes BetterTerminal the default terminal, or gives the choice back to Windows. `None` only reads.
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if enabled && !registry::supported() {
            return Err("Windows 11 22H2 or later is needed for console handoff".to_string());
        }
        registry::set(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("Console handoff is Windows-only".to_string())
    }
}

/// The toggle behind the settings switch and the command palette.
pub fn toggle(_cx: &mut App) {
    let enabled = !status().enabled;
    match set_enabled(enabled) {
        Ok(()) => log::info!("default terminal {}", if enabled { "enabled" } else { "disabled" }),
        Err(error) => log::warn!("{error}"),
    }
}

/// Points the registered class at the current exe after an update moved it.
pub fn ensure_registration() {
    #[cfg(windows)]
    registry::refresh();
}

/// Registers the handoff class for as long as this process runs. The registration lives in the
/// multithreaded apartment of this thread, so COM calls never wait for the UI thread. Consoles
/// handed over are queued on `tx` and opened by a task on the UI thread (see `main`).
pub fn listen(tx: UnboundedSender<(better_term::Pty, Option<String>)>) {
    #[cfg(windows)]
    server::listen(tx);
    #[cfg(not(windows))]
    let _ = tx;
}

#[cfg(windows)]
#[allow(unsafe_op_in_unsafe_fn)]
mod registry {
    use super::{CONSOLE_CLSID, TERMINAL_CLSID, UNDECIDED};
    use std::path::Path;
    use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RegCloseKey, RegCreateKeyW, RegDeleteTreeW, RegOpenKeyW,
        RegQueryValueExW, RegSetValueExW, REG_VALUE_TYPE,
    };

    const STARTUP: &str = r"Console\%%Startup";
    const CLASS_ROOT: &str = r"Software\Classes\CLSID";

    /// A registry key closed when dropped.
    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn open_existing(root: HKEY, path: &str) -> Option<Key> {
        let mut key = HKEY(std::ptr::null_mut());
        let path = wide(path);
        if RegOpenKeyW(root, PCWSTR(path.as_ptr()), &mut key).is_ok() {
            Some(Key(key))
        } else {
            None
        }
    }

    unsafe fn create_subkey(root: HKEY, path: &str) -> Option<Key> {
        let mut key = HKEY(std::ptr::null_mut());
        let path = wide(path);
        if RegCreateKeyW(root, PCWSTR(path.as_ptr()), &mut key).is_ok() {
            Some(Key(key))
        } else {
            None
        }
    }

    unsafe fn set_str(key: HKEY, name: &str, value: &str) -> Result<(), String> {
        let name = wide(name);
        let bytes: Vec<u8> = wide(value).iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let error = RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_VALUE_TYPE(1), Some(bytes.as_slice()));
        if error.is_ok() {
            Ok(())
        } else {
            Err(format!("RegSetValueExW: {error:?}"))
        }
    }

    unsafe fn read_str(key: HKEY, name: &str) -> Option<String> {
        let name = wide(name);
        let mut kind = REG_VALUE_TYPE(0);
        let mut length = 0u32;
        let error = RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, Some(&mut kind), None, Some(&mut length));
        if !error.is_ok() || length == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (length as usize + 1) / 2];
        let error = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr() as *mut u8),
            Some(&mut length),
        );
        if !error.is_ok() {
            return None;
        }
        let units = (length as usize / 2).min(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..units]))
    }

    /// Whether this version of Windows can delegate consoles (Windows 11 22H2 and later).
    pub fn supported() -> bool {
        unsafe {
            let Some(key) = open_existing(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
                return false;
            };
            let build = read_str(key.0, "CurrentBuildNumber").and_then(|text| text.trim().parse::<u32>().ok());
            build.is_some_and(|build| build >= 22621)
        }
    }

    /// Whether our class is the configured terminal (and the console server is OpenConsole's).
    pub fn is_enabled() -> bool {
        unsafe {
            let Some(startup) = open_existing(HKEY_CURRENT_USER, STARTUP) else {
                return false;
            };
            let terminal = read_str(startup.0, "DelegationTerminal");
            let console = read_str(startup.0, "DelegationConsole");
            terminal.is_some_and(|value| value.eq_ignore_ascii_case(TERMINAL_CLSID))
                && console.is_some_and(|value| value.eq_ignore_ascii_case(CONSOLE_CLSID))
        }
    }

    /// Writes the class and the delegation keys, pointing the class at `exe`.
    pub fn make_default(exe: &Path) -> Result<(), String> {
        unsafe {
            let class_key = format!(r"{CLASS_ROOT}\{TERMINAL_CLSID}");
            let Some(class) = create_subkey(HKEY_CURRENT_USER, &class_key) else {
                return Err("could not create the handoff class key".to_string());
            };
            set_str(class.0, "", "BetterTerminal")?;
            let Some(server) = create_subkey(class.0, r"LocalServer32") else {
                return Err("could not create the handoff server key".to_string());
            };
            let quoted = format!("\"{}\" -Embedding", exe.display());
            set_str(server.0, "", &quoted)?;
            let Some(startup) = create_subkey(HKEY_CURRENT_USER, STARTUP) else {
                return Err("could not create the console startup key".to_string());
            };
            set_str(startup.0, "DelegationConsole", CONSOLE_CLSID)?;
            set_str(startup.0, "DelegationTerminal", TERMINAL_CLSID)?;
        }
        Ok(())
    }

    /// Hands the choice back to Windows, unless another terminal took over meanwhile.
    pub fn release_default() -> Result<(), String> {
        unsafe {
            if let Some(startup) = open_existing(HKEY_CURRENT_USER, STARTUP) {
                let ours = read_str(startup.0, "DelegationTerminal")
                    .is_some_and(|value| value.eq_ignore_ascii_case(TERMINAL_CLSID));
                if ours {
                    if read_str(startup.0, "DelegationConsole")
                        .is_some_and(|value| value.eq_ignore_ascii_case(CONSOLE_CLSID))
                    {
                        set_str(startup.0, "DelegationConsole", UNDECIDED)?;
                    }
                    set_str(startup.0, "DelegationTerminal", UNDECIDED)?;
                }
            }
            let class_path = wide(&format!(r"{CLASS_ROOT}\{TERMINAL_CLSID}"));
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(class_path.as_ptr()));
        }
        Ok(())
    }

    /// Repairs the registered path after an update moved the exe (and leaves a changed setting alone).
    pub fn refresh() {
        if !is_enabled() {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = make_default(&exe);
        }
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = std::env::current_exe().map_err(|error| format!("could not find betterterm.exe: {error}"))?;
            make_default(&exe)
        } else {
            release_default()
        }
    }
}

#[cfg(windows)]
#[allow(non_snake_case, clippy::too_many_arguments)]
mod server {
    use std::ffi::c_void;
    use std::io::Write;
    use std::os::windows::io::FromRawHandle;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use better_term::Owned;
    use std::fs::File;
    use futures::channel::mpsc::UnboundedSender;
    use windows::core::{
        implement, IUnknown, IUnknown_Vtbl, Interface, Ref, BOOL, GUID, HRESULT, Result as WinResult,
    };
    use windows::Win32::Foundation::{
        CLASS_E_NOAGGREGATION, DuplicateHandle, DUPLICATE_SAME_ACCESS, E_INVALIDARG, E_NOINTERFACE, HANDLE, S_OK,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoRegisterClassObject, IClassFactory, IClassFactory_Impl, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED,
        REGCLS_MULTIPLEUSE,
    };
    use windows::Win32::System::Pipes::CreatePipe;
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, TranslateMessage};

    /// `TERMINAL_STARTUP_INFO` from microsoft/terminal's ITerminalHandoff.idl.
    #[repr(C)]
    #[allow(dead_code)]
    struct TerminalStartupInfo {
        title: *const u16,
        icon_path: *const u16,
        icon_index: i32,
        x: u32,
        y: u32,
        x_size: u32,
        y_size: u32,
        x_count_chars: u32,
        y_count_chars: u32,
        fill_attribute: u32,
        flags: u32,
        show_window: u16,
    }

    /// The vtable of `ITerminalHandoff3`: the terminal makes the pipes and gets the console ends back.
    #[repr(C)]
    struct Vtbl3 {
        base__: IUnknown_Vtbl,
        establish: unsafe extern "system" fn(*mut c_void, *mut HANDLE, *mut HANDLE, HANDLE, HANDLE, HANDLE, HANDLE, *const TerminalStartupInfo)
            -> HRESULT,
    }

    /// The vtable of `ITerminalHandoff2`: the console already made the pipes.
    #[repr(C)]
    struct Vtbl2 {
        base__: IUnknown_Vtbl,
        establish: unsafe extern "system" fn(*mut c_void, HANDLE, HANDLE, HANDLE, HANDLE, HANDLE, HANDLE, TerminalStartupInfo)
            -> HRESULT,
    }

    static VTBL3: Vtbl3 = Vtbl3 {
        base__: IUnknown_Vtbl { QueryInterface: query_interface, AddRef: add_ref, Release: release },
        establish: establish3,
    };
    static VTBL2: Vtbl2 = Vtbl2 {
        base__: IUnknown_Vtbl { QueryInterface: query_interface, AddRef: add_ref, Release: release },
        establish: establish2,
    };

    /// One handed-over console. The interface pointers are the two vtable fields, so the object can be
    /// recovered from any of them by walking back to the start of the allocation.
    #[repr(C)]
    struct Handoff {
        vtables: (&'static Vtbl3, &'static Vtbl2),
        refcount: AtomicU32,
        tx: UnboundedSender<(better_term::Pty, Option<String>)>,
    }

    /// The object a COM interface pointer belongs to. `this` points at one of its vtable fields.
    unsafe fn object_of(this: *mut c_void) -> *mut Handoff {
        let vtable = *(this as *const *const u8);
        let slots = if vtable == core::ptr::addr_of!(VTBL3) as *const u8 { 1 } else { 2 };
        (this as *mut *const u8).sub(slots) as *mut Handoff
    }

    unsafe extern "system" fn query_interface(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        if iid.is_null() || out.is_null() {
            return E_INVALIDARG;
        }
        let vtable = *(this as *const *const u8);
        let is3 = vtable == core::ptr::addr_of!(VTBL3) as *const u8;
        let matches = *iid == GUID::from_u128(0x00000000_0000_0000_c000_000000000046)
            || (is3 && *iid == GUID::from_u128(0x6F23DA90_15C5_4203_9DB0_64E73F1B1B00))
            || (!is3 && *iid == GUID::from_u128(0xAA6B364F_4A50_4176_9002_0AE755E7B5EF));
        if matches {
            *out = this;
            add_ref(this);
            S_OK
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        let obj = object_of(this);
        (*obj).refcount.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        let obj = object_of(this);
        let remaining = (*obj).refcount.fetch_sub(1, Ordering::Release) - 1;
        if remaining == 0 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(obj));
        }
        remaining
    }

    /// A COM object that answers both handoff versions.
    fn new_handoff(tx: UnboundedSender<(better_term::Pty, Option<String>)>) -> IUnknown {
        let obj = Box::into_raw(Box::new(Handoff { vtables: (&VTBL3, &VTBL2), refcount: AtomicU32::new(1), tx }));
        // SAFETY: the pointer addresses the first vtable field of the object, which is its interface pointer.
        unsafe { IUnknown::from_raw(&(*obj).vtables.0 as *const _ as *mut c_void) }
    }

    /// Reads a BSTR without taking it: COM frees it after the call.
    ///
    /// # Safety
    /// `text` is null or a valid BSTR, which stores its byte length just before it.
    unsafe fn read_bstr(text: *const u16) -> String {
        if text.is_null() {
            return String::new();
        }
        let bytes = *text.cast::<u32>().sub(1) as usize;
        String::from_utf16_lossy(std::slice::from_raw_parts(text, bytes / 2))
    }

    /// Our own copy of a handle COM lends for the length of the call.
    fn own(handle: HANDLE) -> WinResult<Owned> {
        let mut copy = HANDLE::default();
        // SAFETY: both handles belong to this process, and `copy` receives a new one.
        unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                handle,
                GetCurrentProcess(),
                &mut copy,
                0,
                false,
                DUPLICATE_SAME_ACCESS,
            )?;
            Ok(Owned(copy))
        }
    }

    /// A handle we own, as a file COM can be closed with.
    fn file(handle: Owned) -> File {
        // SAFETY: the handle is valid and owned; `File` closes it when dropped.
        unsafe { File::from_raw_handle(handle.into_raw_handle().0) }
    }

    fn pipe() -> WinResult<(Owned, Owned)> {
        let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
        // SAFETY: CreatePipe fills both handles, which we then own.
        unsafe {
            CreatePipe(&mut read, &mut write, None, 0)?;
            Ok((Owned(read), Owned(write)))
        }
    }

    /// A console Windows handed over: resizes travel over its signal pipe, as ConPTY writes them. The
    /// reference and server handles keep the console alive until the session drops.
    struct HandedConsole {
        signal: std::sync::Mutex<File>,
        _reference: Owned,
        _server: Owned,
    }

    impl better_term::ConsoleHandle for HandedConsole {
        fn resize(&self, cols: u16, rows: u16) {
            // PTY_SIGNAL_RESIZE_WINDOW, then the width and height.
            let packet = [8_u16, cols, rows];
            let bytes: Vec<u8> = packet.iter().flat_map(|value| value.to_le_bytes()).collect();
            if let Ok(mut signal) = self.signal.lock() {
                let _ = signal.write_all(&bytes);
            }
        }

        fn close(&self) {}
    }

    /// Queues a taken-over console for the UI thread, which opens a window on it.
    fn adopt(tx: &UnboundedSender<(better_term::Pty, Option<String>)>, pty: better_term::Pty, title: Option<String>) {
        let _ = tx.unbounded_send((pty, title));
    }

    fn hresult(result: WinResult<()>) -> HRESULT {
        match result {
            Ok(()) => S_OK,
            Err(error) => error.code(),
        }
    }

    /// `ITerminalHandoff3::EstablishPtyHandoff`: create the pipes, hand the console over, return theirs.
    unsafe extern "system" fn establish3(
        this: *mut c_void,
        input: *mut HANDLE,
        output: *mut HANDLE,
        signal: HANDLE,
        reference: HANDLE,
        server: HANDLE,
        client: HANDLE,
        startup_info: *const TerminalStartupInfo,
    ) -> HRESULT {
        let obj = object_of(this);
        if input.is_null() || output.is_null() || startup_info.is_null() {
            return E_INVALIDARG;
        }
        hresult((|| {
            // The console reads what we type from one pipe and writes its output to the other.
            let (console_input, our_input) = pipe()?;
            let (our_output, console_output) = pipe()?;
            let signal = std::sync::Mutex::new(file(own(signal)?));
            let reference = own(reference)?;
            let server = own(server)?;
            let client = own(client)?;
            // SAFETY: OpenConsole passes a valid TERMINAL_STARTUP_INFO for the call.
            let title = unsafe { read_bstr((*startup_info).title) };
            let pty = better_term::Pty {
                console: Arc::new(HandedConsole { signal, _reference: reference, _server: server }),
                output: our_output,
                input: our_input,
                process: client,
            };
            adopt(&(*obj).tx, pty, (!title.is_empty()).then_some(title));
            // COM takes these two and closes them once they are marshaled.
            unsafe {
                *input = console_input.into_raw_handle();
                *output = console_output.into_raw_handle();
            }
            Ok(())
        })())
    }

    /// `ITerminalHandoff2::EstablishPtyHandoff`: the console already made the pipes; take copies.
    unsafe extern "system" fn establish2(
        this: *mut c_void,
        input: HANDLE,
        output: HANDLE,
        signal: HANDLE,
        reference: HANDLE,
        server: HANDLE,
        client: HANDLE,
        startup_info: TerminalStartupInfo,
    ) -> HRESULT {
        let obj = object_of(this);
        hresult((|| {
            let signal = std::sync::Mutex::new(file(own(signal)?));
            let reference = own(reference)?;
            let server = own(server)?;
            let client = own(client)?;
            // SAFETY: OpenConsole passes a valid BSTR for the length of the call.
            let title = unsafe { read_bstr(startup_info.title) };
            let pty = better_term::Pty {
                console: Arc::new(HandedConsole { signal, _reference: reference, _server: server }),
                output: own(output)?,
                input: own(input)?,
                process: client,
            };
            adopt(&(*obj).tx, pty, (!title.is_empty()).then_some(title));
            Ok(())
        })())
    }

    #[implement(IClassFactory)]
    struct Factory(UnboundedSender<(better_term::Pty, Option<String>)>);

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> WinResult<()> {
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            if iid.is_null() || object.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let handoff = new_handoff(self.0.clone());
            // SAFETY: the caller receives the one reference `handoff` holds.
            unsafe { *object = Interface::into_raw(handoff) };
            Ok(())
        }

        fn LockServer(&self, _lock: BOOL) -> WinResult<()> {
            Ok(())
        }
    }

    pub fn listen(tx: UnboundedSender<(better_term::Pty, Option<String>)>) {
        let _ = std::thread::Builder::new()
            .name("betterterm-handoff".into())
            .spawn(move || {
                // SAFETY: plain COM calls on this thread; the factory lives until the process exits.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let clsid = GUID::from_u128(super::TERMINAL_GUID);
                let factory: IClassFactory = Factory(tx).into();
                let registered = unsafe {
                    CoRegisterClassObject(&clsid, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
                };
                if registered.is_err() {
                    log::warn!("could not register the default-terminal class");
                    return;
                }
                // COM hands the class object over through the registering thread's message queue, so pump it.
                loop {
                    let mut msg: MSG = unsafe { std::mem::zeroed() };
                    // SAFETY: a zeroed MSG is a valid message descriptor; the queue fills it.
                    let received = unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool();
                    if !received {
                        // WM_QUIT: nothing left to pump, but the class object stays registered
                        std::thread::park();
                        continue;
                    }
                    // SAFETY: msg is a message just removed from the queue.
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        let _ = DispatchMessageW(&msg);
                    }
                }
            });
    }
}
