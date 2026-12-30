//! Per-user launch preferences. The actual Run value is the source of truth for
//! Windows sign-in. Allows taking over an older VKLight entry while never
//! overwriting an unrelated executable.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{Foundation::*, System::Registry::*},
    core::w,
};
const KEY: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE: *const u16 = w!("VKLight.1.3");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoginState {
    #[default]
    Off,
    Current,
    OtherVkLight,
    Conflict,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    pub auto_push: bool,
    pub tray: bool,
    pub close_to_tray: bool,
}
pub fn home() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("找不到本机设置目录")?)
            .join("VKLightRust"),
    )
}
impl Options {
    pub fn load() -> Result<Self> {
        Self::from(&home()?.join("resident-1.3.json"))
    }
    fn from(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let v: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
        let flag = |key: &str| v[key].as_bool().context("常驻设置无效");
        Ok(Self {
            auto_push: flag("auto_push")?,
            tray: flag("tray")?,
            close_to_tray: flag("close_to_tray")?,
        })
    }
    pub fn save(self) -> Result<()> {
        let path = home()?.join("resident-1.3.json");
        self.write(&path)
    }
    fn write(self, path: &Path) -> Result<()> {
        let data = serde_json::json!({"auto_push":self.auto_push,"tray":self.tray,"close_to_tray":self.close_to_tray});
        fs::create_dir_all(path.parent().context("缺少设置文件夹")?)?;
        let tmp = path.with_extension("json.new");
        fs::write(&tmp, serde_json::to_vec_pretty(&data)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
    // Invalid configuration or an inaccessible tray must never leave an invisible window.
    pub fn launch(self, restored: bool, icon: bool) -> (bool, bool) {
        (restored && self.auto_push, restored && icon && self.tray)
    }
}
fn command(path: &Path) -> Result<Vec<u16>> {
    let mut value = vec![34];
    value.extend(path.as_os_str().encode_wide());
    value.extend("\" --login".encode_utf16());
    ensure!(
        path.is_absolute() && value.len() < 260 && !value.contains(&0),
        "自启路径过长或无效，请移到较短的绝对路径"
    );
    value.push(0);
    Ok(value)
}

fn is_vklight_entry(raw: &[u16]) -> bool {
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    let text = String::from_utf16_lossy(&raw[..end]);
    let trimmed = text.trim();
    let Some(rest) = trimmed.strip_prefix('"') else {
        return false;
    };
    let Some(path) = rest.strip_suffix("\" --login") else {
        return false;
    };
    let name = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    (name.starts_with("panelite") || name.starts_with("vklight")) && name.ends_with(".exe")
}

fn inspect_key(key: *const u16, expected: &[u16]) -> Result<LoginState> {
    let mut bytes = [0u16; 512];
    let mut len = size_of_val(&bytes) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            VALUE,
            RRF_RT_REG_SZ,
            null_mut(),
            bytes.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(LoginState::Off);
    }
    ensure!(rc == 0, "无法读取登录项，系统代码 {rc}");
    let slice = bytes.get(..len as usize / 2).unwrap_or(&[]);
    if slice == expected {
        Ok(LoginState::Current)
    } else if is_vklight_entry(slice) {
        Ok(LoginState::OtherVkLight)
    } else {
        Ok(LoginState::Conflict)
    }
}

pub fn login_state() -> Result<LoginState> {
    inspect_key(KEY, &command(&std::env::current_exe()?)?)
}

pub fn login() -> Result<bool> {
    match login_state()? {
        LoginState::Current => Ok(true),
        LoginState::Off | LoginState::OtherVkLight => Ok(false),
        LoginState::Conflict => anyhow::bail!("同名登录项指向其他程序，已保留原值"),
    }
}

pub fn set_login(enable: bool) -> Result<()> {
    let value = command(&std::env::current_exe()?)?;
    change_key(KEY, &value, enable)
}

fn change_key(key: *const u16, value: &[u16], enable: bool) -> Result<()> {
    match inspect_key(key, value)? {
        LoginState::Conflict => anyhow::bail!("同名登录项指向其他程序，已保留原值"),
        LoginState::Current if enable => return Ok(()),
        LoginState::Off if !enable => return Ok(()),
        _ => {}
    }
    let rc = unsafe {
        if enable {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                VALUE,
                REG_SZ,
                value.as_ptr().cast(),
                size_of_val(value) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key, VALUE)
        }
    };
    ensure!(rc == 0, "登录项设置失败，系统代码 {rc}");
    let expected = if enable {
        LoginState::Current
    } else {
        LoginState::Off
    };
    ensure!(inspect_key(key, value)? == expected, "登录项验证失败");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_in_and_restore() -> Result<()> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tmp/tests/settings-{}.json", std::process::id()));
        let initial = Options::from(&path)?;
        assert_eq!(initial.launch(true, true), (false, false));
        let all = Options {
            auto_push: true,
            tray: true,
            close_to_tray: true,
        };
        all.write(&path)?;
        assert_eq!(Options::from(&path)?, all);
        assert_eq!(all.launch(false, true), (false, false));
        assert_eq!(all.launch(true, false), (true, false));
        assert_eq!(all.launch(true, true), (true, true));
        fs::write(&path, "{}")?;
        assert!(Options::from(&path).is_err());
        fs::remove_file(path)?;
        Ok(())
    }
    #[test]
    fn quoted_launch() {
        let cmd = command(Path::new(r"D:\Apps\VK 轻屏\VKLight.exe")).unwrap();
        assert_eq!(
            String::from_utf16_lossy(&cmd[..cmd.len() - 1]),
            r#""D:\Apps\VK 轻屏\VKLight.exe" --login"#
        );
        assert!(is_vklight_entry(&cmd));
        let other: Vec<u16> = "\"C:\\Other\\app.exe\" --login\0".encode_utf16().collect();
        assert!(!is_vklight_entry(&other));
        assert!(command(Path::new("relative.exe")).is_err());
    }
}

// This volatile test key is never the Windows Run key. The real login preference stays untouched.
#[test]
fn isolated_registry_roundtrip() -> Result<()> {
    let name = format!(
        r"Software\VKLight.Test.{}.{}",
        std::process::id(),
        crate::thermal_link::tick()
    );
    let key: Vec<_> = name.encode_utf16().chain([0]).collect();
    let mut handle = null_mut();
    let mut disposition = 0;
    unsafe {
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_VOLATILE,
            KEY_READ | KEY_WRITE,
            std::ptr::null(),
            &mut handle,
            &mut disposition,
        );
        ensure!(rc == 0, "无法创建隔离测试键 {rc}");
        RegCloseKey(handle);
        ensure!(disposition == REG_CREATED_NEW_KEY, "测试键冲突");
    }
    let result = (|| -> Result<()> {
        let cmd = command(&std::env::current_exe()?)?;
        let old_vk = command(Path::new(r"C:\Old\VKLight-1.6.1\VKLight.exe"))?;
        assert_eq!(inspect_key(key.as_ptr(), &cmd)?, LoginState::Off);
        change_key(key.as_ptr(), &old_vk, true)?;
        assert_eq!(inspect_key(key.as_ptr(), &cmd)?, LoginState::OtherVkLight);
        change_key(key.as_ptr(), &cmd, true)?;
        assert_eq!(inspect_key(key.as_ptr(), &cmd)?, LoginState::Current);
        let foreign: Vec<u16> = "\"C:\\Other\\tool.exe\"\0".encode_utf16().collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                VALUE,
                REG_SZ,
                foreign.as_ptr().cast(),
                size_of_val(foreign.as_slice()) as u32,
            );
        }
        assert_eq!(inspect_key(key.as_ptr(), &cmd)?, LoginState::Conflict);
        assert!(change_key(key.as_ptr(), &cmd, true).is_err());
        assert!(change_key(key.as_ptr(), &cmd, false).is_err());
        Ok(())
    })();
    let rc = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr()) };
    ensure!(rc == 0, "测试键回收失败 {rc}");
    result
}
