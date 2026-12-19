//! Per-user, opt-in launch at sign-in. Never overwrite an unrelated entry.
use std::{io, os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::{
    w,
    Win32::{Foundation::*, System::Registry::*},
};
#[cfg(test)]
const RUN: *const u16 = w!("Software\\NrDesk-Startup-Test-948B6AFF");
#[cfg(not(test))]
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: *const u16 = w!("NrDesk");
fn command() -> io::Result<Vec<u16>> {
    let exe = std::env::current_exe()?;
    let value: Vec<_> = "\""
        .encode_utf16()
        .chain(exe.as_os_str().encode_wide())
        .chain("\" --tray\0".encode_utf16())
        .collect();
    if value.len() > 260 {
        return Err(io::Error::other("The startup path is too long."));
    }
    Ok(value)
}
fn read() -> io::Result<Option<Vec<u16>>> {
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    match code {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => {
            buf.truncate(len as usize / 2);
            Ok(Some(buf))
        }
        _ => Err(io::Error::from_raw_os_error(code as i32)),
    }
}
pub fn enabled() -> bool {
    matches!((read(),command()),(Ok(Some(actual)),Ok(expected)) if actual==expected)
}
pub fn set(enable: bool) -> io::Result<()> {
    let desired = command()?;
    let old = read()?;
    if old.as_ref().is_some_and(|c| *c != desired) {
        return Err(io::Error::other(
            "Another NrDesk startup entry already exists.",
        ));
    }
    if old.is_some() == enable {
        return Ok(());
    }
    let code = unsafe {
        if enable {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                desired.as_ptr().cast(),
                (desired.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if code != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    Ok(())
}
#[test]
fn tray_command() {
    let value = command().unwrap();
    assert_eq!(
        String::from_utf16(&value).unwrap(),
        format!(
            "\"{}\" --tray\0",
            std::env::current_exe().unwrap().display()
        )
    );
}

// Exercise the real Windows string format using a test key outside Run.
#[test]
fn toggle_test_key() {
    assert_eq!(read().unwrap(), None);
    set(true).unwrap();
    assert!(enabled());
    set(false).unwrap();
    assert!(!enabled());
    unsafe {
        RegDeleteKeyW(HKEY_CURRENT_USER, RUN);
    }
}
