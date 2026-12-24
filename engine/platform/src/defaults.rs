//! The devices the operating system hands to programs that ask for "the default one".
//!
//! Changing them is a system-wide setting, so callers must have the user's consent, remember what
//! was there before, and put it back.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Playback,
    Recording,
}

/// Device ids are the system's own, without the `host:` prefix that the audio engine adds.
pub trait Defaults: Send + Sync {
    /// One id per role. Windows keeps three: ordinary programs, multimedia and communication. Empty
    /// where no device exists.
    fn get(&self, flow: Flow) -> Result<Vec<String>, String>;
    fn set(&self, flow: Flow, role: usize, id: &str) -> Result<(), String>;
    /// Arranges for `--release-microphone <dir>` to run at the next login, in case Voxform cannot
    /// put things back itself because the computer loses power. `None` cancels that.
    fn remind(&self, dir: Option<&Path>);
}

/// The running system.
pub struct System;

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    use windows::{
        core::{w, Interface, GUID, HRESULT, PCWSTR},
        Win32::{
            Foundation::{ERROR_NOT_FOUND, S_FALSE, S_OK},
            Media::Audio::{eCapture, eRender, ERole, IMMDeviceEnumerator, MMDeviceEnumerator},
            System::{
                Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
                Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
            },
        },
    };

    const ROLES: i32 = 3;
    const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const RUN_ONCE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce");

    /// What the Windows sound settings use to change a default device. Microsoft does not document
    /// it, but it has been the same since Windows 7. Only the last method here is called; the others
    /// keep its place in the table. Every change is read back through the documented interface.
    #[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: windows_core::IUnknown {
        fn get_mix_format(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        fn get_device_format(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
        fn reset_device_format(&self, id: PCWSTR) -> HRESULT;
        fn set_device_format(&self, id: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
        fn get_processing_period(&self, id: PCWSTR, default: i32, normal: *mut i64, least: *mut i64) -> HRESULT;
        fn set_processing_period(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
        fn get_share_mode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn set_share_mode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn get_property_value(&self, id: PCWSTR, store: i32, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn set_property_value(&self, id: PCWSTR, store: i32, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn set_default_endpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
    }

    fn com<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Result<T, String> {
        // Fails on a thread that already uses the other threading model, which is fine for us.
        let r = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let out = f().map_err(|e| e.message());
        if r == S_OK || r == S_FALSE {
            unsafe { CoUninitialize() };
        }
        out
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    impl Defaults for System {
        fn get(&self, flow: Flow) -> Result<Vec<String>, String> {
            let flow = if flow == Flow::Playback { eRender } else { eCapture };
            com(|| unsafe {
                let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                (0..ROLES)
                    .map(|role| match all.GetDefaultAudioEndpoint(flow, ERole(role)) {
                        Ok(d) => {
                            let id = d.GetId()?;
                            let s = id.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(id.0 as *const c_void));
                            Ok(s)
                        }
                        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(String::new()),
                        Err(e) => Err(e),
                    })
                    .collect()
            })
        }

        fn set(&self, _: Flow, role: usize, id: &str) -> Result<(), String> {
            let id = wide(id.as_ref());
            com(|| unsafe {
                let p: windows_core::IUnknown = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
                p.cast::<IPolicyConfig>()?.set_default_endpoint(PCWSTR(id.as_ptr()), role as i32).ok()
            })
        }

        fn remind(&self, dir: Option<&Path>) {
            let line = dir.zip(std::env::current_exe().ok()).map(|(d, exe)| {
                let mut s = std::ffi::OsString::from("\"");
                s.push(exe);
                s.push("\" --release-microphone \"");
                s.push(d);
                s.push("\"");
                wide(&s)
            });
            unsafe {
                match line {
                    // Windows ignores longer entries.
                    Some(l) if l.len() <= 260 => {
                        let _ = RegSetKeyValueW(
                            HKEY_CURRENT_USER,
                            RUN_ONCE,
                            w!("Voxform"),
                            REG_SZ.0,
                            Some(l.as_ptr() as *const c_void),
                            (l.len() * 2) as u32,
                        );
                    }
                    _ => {
                        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_ONCE, w!("Voxform"));
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
impl Defaults for System {
    fn get(&self, _: Flow) -> Result<Vec<String>, String> {
        Err("Voxform cannot change the default microphone on this system.".into())
    }
    fn set(&self, _: Flow, _: usize, _: &str) -> Result<(), String> {
        Err("Voxform cannot change the default microphone on this system.".into())
    }
    fn remind(&self, _: Option<&Path>) {}
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
impl Defaults for System {
    fn get(&self, flow: Flow) -> Result<Vec<String>, String> {
        let what = if flow == Flow::Playback { "get-default-sink" } else { "get-default-source" };
        super::managed::pactl(&[what]).map(|s| vec![s.trim().to_string()])
    }
    fn set(&self, flow: Flow, _: usize, id: &str) -> Result<(), String> {
        let what = if flow == Flow::Playback { "set-default-sink" } else { "set-default-source" };
        super::managed::pactl(&[what, id]).map(drop)
    }
    /// The virtual microphone disappears at logout, and the default goes with it.
    fn remind(&self, _: Option<&Path>) {}
}

/// Starts a program with administrator rights and waits until it has ended. Windows asks the user
/// first. `Ok(false)` means that they said no.
#[cfg(target_os = "windows")]
pub fn run_elevated(exe: &Path, args: &str) -> Result<bool, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, ERROR_CANCELLED},
            System::Threading::{WaitForSingleObject, INFINITE},
            UI::{
                Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
    };
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (file, dir) = (wide(exe.as_os_str()), wide(exe.parent().unwrap_or(exe).as_os_str()));
    let args = wide(args.as_ref());
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut i) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(false) } else { Err(e.message()) };
        }
        if !i.hProcess.is_invalid() {
            WaitForSingleObject(i.hProcess, INFINITE);
            let _ = CloseHandle(i.hProcess);
        }
    }
    Ok(true)
}

#[cfg(not(target_os = "windows"))]
pub fn run_elevated(_: &Path, _: &str) -> Result<bool, String> {
    Err("Only needed on Windows.".into())
}
