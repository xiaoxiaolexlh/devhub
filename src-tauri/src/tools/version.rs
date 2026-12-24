use super::state::ToolState;
use std::path::Path;

/// 只读取已登记的程序，不启动工具，也不修改安装记录。
pub(super) fn installed_version(state: &ToolState) -> String {
    installed_version_with(state, read_exe_version)
}

fn installed_version_with(state: &ToolState, read: impl FnOnce(&Path) -> Option<String>) -> String {
    read(Path::new(&state.exe_path))
        .and_then(|version| valid_version(&version))
        .unwrap_or_else(|| state.version.clone())
}

fn valid_version(value: &str) -> Option<String> {
    let value = value.trim().trim_start_matches(['v', 'V']);
    let core = value.split(['-', '+']).next()?;
    let parts = core
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if parts.len() < 2 || parts.iter().all(|part| *part == 0) {
        return None;
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
    {
        return None;
    }
    Some(value.to_string())
}

#[cfg(not(windows))]
fn read_exe_version(_path: &Path) -> Option<String> {
    None
}

#[cfg(windows)]
fn read_exe_version(path: &Path) -> Option<String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FFI_SIGNATURE,
        VS_FIXEDFILEINFO,
    };

    // 返回指针和长度的单位由查询类型决定，字符串为 UTF-16 字符数，其它为字节数。
    fn query(data: &[u32], block: &str) -> Option<(*const c_void, usize)> {
        let block: Vec<u16> = block.encode_utf16().chain(Some(0)).collect();
        let mut result = std::ptr::null_mut();
        let mut length = 0;
        let ok = unsafe {
            VerQueryValueW(
                data.as_ptr().cast(),
                block.as_ptr(),
                &mut result,
                &mut length,
            )
        };
        (ok != 0 && !result.is_null() && length > 0)
            .then_some((result.cast_const(), length as usize))
    }

    let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if name.is_empty() || name.contains(&0) {
        return None;
    }
    name.push(0);
    let size = unsafe { GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    // 用 u32 分配以满足固定版本结构的对齐要求。
    let mut data = vec![0u32; (size as usize).div_ceil(4)];
    if unsafe { GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }

    let mut translations = Vec::new();
    if let Some((table, length)) = query(&data, "\\VarFileInfo\\Translation") {
        // Windows 返回的表由语言和代码页两个 WORD 组成。
        let bytes = unsafe { std::slice::from_raw_parts(table.cast::<u8>(), length) };
        for pair in bytes.chunks_exact(4) {
            translations.push((
                u16::from_le_bytes([pair[0], pair[1]]),
                u16::from_le_bytes([pair[2], pair[3]]),
            ));
        }
    }
    // 兼容带字符串版本但未声明 Translation 的资源。
    for pair in [(0x0409, 1200), (0x0409, 1252), (0, 1200), (0, 1252)] {
        if !translations.contains(&pair) {
            translations.push(pair);
        }
    }
    for field in ["ProductVersion", "FileVersion"] {
        for (language, codepage) in &translations {
            let block = format!("\\StringFileInfo\\{language:04x}{codepage:04x}\\{field}");
            if let Some((text, length)) = query(&data, &block) {
                let text = unsafe { std::slice::from_raw_parts(text.cast::<u16>(), length) };
                let end = text.iter().position(|ch| *ch == 0).unwrap_or(text.len());
                if let Some(version) = valid_version(&String::from_utf16_lossy(&text[..end])) {
                    return Some(version);
                }
            }
        }
    }

    let (fixed, length) = query(&data, "\\")?;
    if length < std::mem::size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    let fixed = unsafe { fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    if fixed.dwSignature != VS_FFI_SIGNATURE as u32 {
        return None;
    }
    for (high, low) in [
        (fixed.dwProductVersionMS, fixed.dwProductVersionLS),
        (fixed.dwFileVersionMS, fixed.dwFileVersionLS),
    ] {
        let parts = [high >> 16, high & 0xffff, low >> 16, low & 0xffff];
        let count = if parts[3] == 0 { 3 } else { 4 };
        let version = parts[..count]
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(".");
        if let Some(version) = valid_version(&version) {
            return Some(version);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded() -> ToolState {
        ToolState {
            version: "0.12.2".into(),
            exe_path: "C:/tools/arke/arke.exe".into(),
            installed_at: "original install time".into(),
            last_checked: "original check time".into(),
        }
    }

    #[test]
    fn an_application_self_update_overrides_the_download_record_without_changing_it() {
        let state = recorded();
        let before = serde_json::to_value(&state).unwrap();
        let version = installed_version_with(&state, |path| {
            assert_eq!(path, Path::new(&state.exe_path));
            Some("0.14.2".into())
        });
        assert_eq!(version, "0.14.2");
        assert!(!super::super::is_newer("0.14.2", &version));
        assert!(super::super::is_newer("0.14.3", &version));
        assert_eq!(serde_json::to_value(&state).unwrap(), before);
    }

    #[test]
    fn a_manually_replaced_older_executable_is_also_authoritative() {
        assert_eq!(
            installed_version_with(&recorded(), |_| Some("0.11.0".into())),
            "0.11.0"
        );
    }

    #[test]
    fn unavailable_or_invalid_metadata_keeps_the_recorded_version() {
        for result in [
            None,
            Some(""),
            Some("unknown"),
            Some("0.0.0.0"),
            Some("0..14.2"),
        ] {
            assert_eq!(
                installed_version_with(&recorded(), |_| result.map(str::to_string)),
                "0.12.2"
            );
        }
        let state = ToolState {
            exe_path: "does-not-exist.exe".into(),
            ..recorded()
        };
        assert_eq!(installed_version(&state), state.version);
    }

    #[test]
    fn product_versions_preserve_valid_suffixes_and_reject_descriptive_text() {
        for (input, expected) in [
            (" v0.14.2 ", Some("0.14.2")),
            ("4.34", Some("4.34")),
            ("1.4.1.1032", Some("1.4.1.1032")),
            ("0.6.79-beta.20261209.1", Some("0.6.79-beta.20261209.1")),
            ("1.2.3+build.42", Some("1.2.3+build.42")),
            ("1.2.3 (release)", None),
            ("1,2,3,0", None),
            ("0.0.0.0", None),
        ] {
            assert_eq!(valid_version(input).as_deref(), expected, "{input}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn reads_a_real_windows_version_resource_without_executing_the_file() {
        let path =
            Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/kernel32.dll");
        let version = read_exe_version(&path).expect("Windows DLL has a version resource");
        assert!(valid_version(&version).is_some());
        assert!(super::super::parse_version(&version).len() >= 2);
    }

    /// 只读验证现有安装，路径和预期版本由调用方提供。
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn native_installed_tool_version_probe() {
        let path = std::env::var("DEVHUB_TEST_TOOL_EXE").expect("tool path");
        let expected = std::env::var("DEVHUB_TEST_TOOL_VERSION").expect("expected file version");
        let state = ToolState {
            exe_path: path,
            ..recorded()
        };
        let version = installed_version(&state);
        assert_eq!(version, expected);
        assert!(!super::super::is_newer(&expected, &version));
        println!("recorded={}, actual={version}", state.version);
    }
}
