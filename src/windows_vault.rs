use super::{KEY, SERVICE};
use windows::Security::Credentials::{PasswordCredential, PasswordVault};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

pub fn restore() -> Result<Option<String>, String> {
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let result = PasswordVault::new()
        .and_then(|v| v.Retrieve(&SERVICE.into(), &KEY.into()))
        .and_then(|c| {
            c.RetrievePassword()?;
            c.Password()
        });
    if initialized {
        unsafe { RoUninitialize() }
    }
    match result {
        Ok(s) => Ok(Some(s.to_string_lossy())),
        Err(e) if e.code().0 as u32 == 0x80070490 => Ok(None),
        Err(_) => Err("无法读取 Windows 凭据，请重新登录".into()),
    }
}
pub fn remember(cookie: &str) -> Result<(), String> {
    PasswordVault::new()
        .and_then(|v| {
            v.Add(&PasswordCredential::CreatePasswordCredential(
                &SERVICE.into(),
                &KEY.into(),
                &cookie.into(),
            )?)
        })
        .map_err(|_| "凭据保存失败，仅本次登录有效".into())
}
pub fn forget() -> Result<(), String> {
    match PasswordVault::new().and_then(|v| v.Remove(&v.Retrieve(&SERVICE.into(), &KEY.into())?)) {
        Ok(()) => Ok(()),
        Err(e) if e.code().0 as u32 == 0x80070490 => Ok(()),
        Err(_) => Err("无法清除 Windows 凭据".into()),
    }
}
