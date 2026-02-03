use std::env;
use std::ffi::OsString;
use std::fs;

use std::os::windows::ffi::OsStrExt;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ELEVATION_REQUIRED, HANDLE, MAX_PATH};
use windows_sys::Win32::System::Console::{FreeConsole, SetConsoleCtrlHandler};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CreateProcessW, GetExitCodeProcess, GetStartupInfoW, INFINITE,
    PROCESS_INFORMATION, ResumeThread, STARTUPINFOW, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHFILEINFOW, SHGFI_EXETYPE, SHGetFileInfoW,
    ShellExecuteExW,
};

/// RAII wrapper for automatically closing handles (equivalent to C++ unique_handle)
struct UniqueHandle(HANDLE);
impl Drop for UniqueHandle {
    fn drop(&mut self) {
        // In windows-sys, HANDLE is typically *mut c_void.
        // Check for valid handle (exclude null and INVALID_HANDLE_VALUE)
        if !self.0.is_null() && self.0 != -1isize as HANDLE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

unsafe extern "system" fn ctrl_handler(_: u32) -> i32 {
    1 // TRUE: Ignore the signal and let the child process handle it
}

fn to_u16_vec(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn get_shim_info() -> (Option<String>, Option<String>) {
    unsafe {
        let mut buffer = [0u16; MAX_PATH as usize + 2];
        let len = GetModuleFileNameW(std::ptr::null_mut(), buffer.as_mut_ptr(), MAX_PATH);
        if len == 0 || len >= MAX_PATH {
            eprintln!("Shim: Filename too long.");
            return (None, None);
        }

        let exe_path = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
        let shim_path = exe_path.with_extension("shim");
        let cur_dir = exe_path
            .parent()
            .unwrap_or(Path::new("."))
            .to_string_lossy();

        let content = match fs::read_to_string(&shim_path) {
            Ok(c) => c,
            Err(_) => {
                eprintln!("Cannot open shim file.");
                return (None, None);
            }
        };

        let mut path = None;
        let mut args = None;

        for line in content.lines() {
            let line = line.trim();
            if line.len() < 7 || !line[4..7].contains('=') {
                continue;
            }

            let value = line[7..].trim().to_string();
            if line.starts_with("path") {
                // Handle path quoting if it contains spaces
                if value.contains(' ') && !value.starts_with('"') {
                    path = Some(format!("\"{}\"", value));
                } else {
                    path = Some(value);
                }
            } else if line.starts_with("args") {
                // Replace %~dp0 macro with the current executable directory
                args = Some(value.replace("%~dp0", &cur_dir));
            }
        }
        (path, args)
    }
}

fn get_raw_tail_args() -> Option<String> {
    unsafe {
        let cmd = GetCommandLineW();
        if cmd.is_null() {
            return None;
        }

        let argv0 = env::args_os().next()?;
        let argv0_len = argv0.encode_wide().count();

        // Account for quotes around the first argument
        let offset = if *cmd == b'"' as u16 {
            argv0_len + 2
        } else {
            argv0_len
        };

        let mut p = cmd.add(offset);
        let mut buf = Vec::new();

        while *p != 0 {
            buf.push(*p);
            p = p.add(1);
        }

        String::from_utf16(&buf).ok()
    }
}

fn main() {
    let (target_path, target_args) = get_shim_info();
    let target_path = match target_path {
        Some(p) => p,
        None => return,
    };

    let mut target_args = target_args.unwrap_or_default();
    if let Some(extra) = get_raw_tail_args() {
        if !target_args.is_empty() && !extra.starts_with(' ') {
            target_args.push(' ');
        }
        target_args.push_str(&extra);
    }

    let full_cmd = format!("{} {}", target_path, target_args);
    let mut cmd_u16 = to_u16_vec(&full_cmd);

    unsafe {
        // 1. Detect if the target is a GUI application
        let unquoted = target_path.replace('"', "");
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        let ret = SHGetFileInfoW(
            to_u16_vec(&unquoted).as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_EXETYPE,
        );
        let is_windows_app = (ret >> 16) != 0;

        if is_windows_app {
            FreeConsole();
        }

        // 2. Job Object setup to ensure child process dies with parent
        let job = UniqueHandle(CreateJobObjectW(null(), null()));
        let mut jeli: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        jeli.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &jeli as *const _ as _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );

        // 3. Launch child process
        let mut si: STARTUPINFOW = std::mem::zeroed();
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        GetStartupInfoW(&mut si);

        let success = CreateProcessW(
            null(),
            cmd_u16.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_SUSPENDED,
            null(),
            null(),
            &si,
            &mut pi,
        );

        let mut h_process: HANDLE = std::ptr::null_mut();
        let mut h_thread: HANDLE = std::ptr::null_mut();

        if success != 0 {
            h_process = pi.hProcess;
            h_thread = pi.hThread;
            AssignProcessToJobObject(job.0, h_process);
            ResumeThread(h_thread);
        } else if std::io::Error::last_os_error().raw_os_error()
            == Some(ERROR_ELEVATION_REQUIRED as i32)
        {
            // 4. Fallback: Request elevation if required (UAC)
            let path_u16 = to_u16_vec(&unquoted);
            let params_u16 = to_u16_vec(&target_args);

            let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
            sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = SEE_MASK_NOCLOSEPROCESS;

            // Pointers are safe as path_u16/params_u16 live until the end of the scope
            sei.lpFile = path_u16.as_ptr();
            sei.lpParameters = params_u16.as_ptr();
            sei.nShow = 5; // SW_SHOW

            if ShellExecuteExW(&mut sei) != 0 {
                h_process = sei.hProcess;
            }
        }

        if h_process != std::ptr::null_mut() {
            let _p_guard = UniqueHandle(h_process);
            let _t_guard = UniqueHandle(h_thread);

            SetConsoleCtrlHandler(Some(ctrl_handler), 1);

            // For Console apps, wait for termination and forward exit code
            if !is_windows_app {
                WaitForSingleObject(h_process, INFINITE);
                let mut exit_code = 0u32;
                GetExitCodeProcess(h_process, &mut exit_code);
                std::process::exit(exit_code as i32);
            }
        }
    }
}
