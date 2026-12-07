//! Resolve directory expressions against a fresh Windows environment, without a shell.
use crate::environment::{self, EnvironmentScope};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryTarget {
    pub expression: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<EnvironmentScope>,
    /// A selected PATH member, identified by path rather than mutable list position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
}

#[derive(Serialize)]
pub struct DirectoryResult {
    target: DirectoryTarget,
    path: Option<String>,
    error: Option<String>,
}

fn unquote(input: &str) -> &str {
    let input = input.trim();
    input
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(input)
}

fn variable_name(expression: &str) -> Option<&str> {
    expression
        .strip_prefix('%')?
        .strip_suffix('%')
        .filter(|name| !name.is_empty() && !name.contains('%'))
}

fn expand(
    input: &str,
    environment: &HashMap<String, String>,
    stack: &mut Vec<String>,
) -> Result<String, String> {
    if stack.len() >= 32 {
        return Err("环境变量引用层级过多或存在循环".into());
    }
    let mut rest = input;
    let mut result = String::new();
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        let Some(end) = tail.find('%') else {
            result.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let name = &tail[..end];
        let key = name.to_uppercase();
        let value = environment
            .get(&key)
            .ok_or_else(|| format!("环境变量不存在：%{name}%"))?;
        if stack.contains(&key) {
            return Err(format!("环境变量存在循环引用：%{name}%"));
        }
        stack.push(key);
        result.push_str(&expand(value, environment, stack)?);
        stack.pop();
        if result.len() > 131_072 {
            return Err("解析后的目录路径过长".into());
        }
        rest = &tail[end + 1..];
    }
    result.push_str(rest);
    Ok(result)
}

fn path_error(path: &str) -> Option<String> {
    if !Path::new(path).is_absolute() {
        return Some("请输入完整目录路径，例如 D:\\Projects 或 %TEMP%".into());
    }
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_dir() => Some("该路径是文件，请输入目录路径".into()),
        Ok(_) => match std::fs::read_dir(path) {
            Ok(_) => None,
            Err(error) => Some(io_error(error)),
        },
        Err(error) => Some(io_error(error)),
    }
}

fn io_error(error: std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "目录不存在".into(),
        std::io::ErrorKind::PermissionDenied => "没有访问此目录的权限".into(),
        _ => format!("无法访问目录：{error}"),
    }
}

fn normalize(path: &str) -> String {
    crate::commands::normalize_input_path(unquote(path))
}

fn same_path(left: &str, right: &str) -> bool {
    normalize(left).eq_ignore_ascii_case(&normalize(right))
}

fn resolve_with(
    target: &DirectoryTarget,
    environment: &HashMap<String, String>,
) -> Result<Vec<DirectoryResult>, String> {
    let expression = unquote(&target.expression);
    if expression.is_empty() || expression.contains(['\0', '\r', '\n']) || expression.len() > 32_767
    {
        return Err("请输入有效的目录路径或 %变量名%".into());
    }
    let value = if let Some(scope) = target.scope {
        let name = variable_name(expression).ok_or("请选择一个完整的环境变量")?;
        let variable = environment::read_variable(scope, name)?;
        match variable.value_type {
            1 => variable.value,
            2 => expand(&variable.value, environment, &mut Vec::new())?,
            _ => return Err("此变量不是字符串，无法解析为目录".into()),
        }
    } else if let Some(name) = expression.strip_prefix("known:") {
        let path = match name {
            "desktop" => dirs::desktop_dir(),
            "downloads" => dirs::download_dir(),
            "documents" => dirs::document_dir(),
            _ => return Err("未知的系统文件夹".into()),
        };
        path.ok_or("无法读取系统文件夹位置")?
            .to_string_lossy()
            .into_owned()
    } else {
        expand(expression, environment, &mut Vec::new())?
    };
    let list = variable_name(expression).is_some_and(|name| name.eq_ignore_ascii_case("path"));
    if value.trim().is_empty() {
        return Err("变量值为空，没有可打开的目录".into());
    }
    let paths: Vec<&str> = if list {
        value
            .split(';')
            .filter(|path| !unquote(path).is_empty())
            .collect()
    } else {
        vec![&value]
    };
    let mut results: Vec<DirectoryResult> = Vec::new();
    for path in paths {
        let path = normalize(path);
        if target
            .member
            .as_ref()
            .is_some_and(|member| !same_path(member, &path))
        {
            continue;
        }
        if results.iter().any(|result| {
            result
                .path
                .as_ref()
                .is_some_and(|existing| same_path(existing, &path))
        }) {
            continue;
        }
        let mut item_target = target.clone();
        if list {
            item_target.member = Some(path.clone());
        }
        results.push(DirectoryResult {
            target: item_target,
            error: path_error(&path),
            path: Some(path),
        });
    }
    if results.is_empty() {
        return Err(if target.member.is_some() {
            "该目录已不在变量列表中，请重新输入变量并选择目录"
        } else {
            "变量值为空，没有可打开的目录"
        }
        .into());
    }
    Ok(results)
}

fn resolve(target: &DirectoryTarget) -> Result<Vec<DirectoryResult>, String> {
    resolve_with(target, &current_environment()?)
}

#[tauri::command]
pub async fn directory_resolve(target: DirectoryTarget) -> Result<Vec<DirectoryResult>, String> {
    tauri::async_runtime::spawn_blocking(move || resolve(&target))
        .await
        .map_err(|e| e.to_string())?
}

fn checked_path(results: Vec<DirectoryResult>, expected_path: &str) -> Result<String, String> {
    if results.len() != 1 {
        return Err("请选择一个目录后打开".into());
    }
    let result = results.into_iter().next().unwrap();
    if let Some(error) = result.error {
        return Err(error);
    }
    let path = result.path.ok_or("无法解析目录位置")?;
    if !same_path(&path, expected_path) {
        return Err("目录位置已改变，请刷新预览后再打开".into());
    }
    Ok(path)
}

#[tauri::command]
pub async fn directory_open(
    app: tauri::AppHandle,
    target: DirectoryTarget,
    expected_path: String,
    method_id: Option<String>,
) -> Result<(), String> {
    let path = tauri::async_runtime::spawn_blocking(move || {
        checked_path(resolve(&target)?, &expected_path)
    })
    .await
    .map_err(|e| e.to_string())??;
    let method_id = match method_id {
        Some(id) => id,
        None => {
            let settings = crate::commands::get_settings();
            crate::commands::resolve_primary_open_method(&settings)
                .ok_or("请先在设置中配置可用的打开方式")?
                .id
                .clone()
        }
    };
    crate::commands::open_with_method(app, method_id, path).await
}

#[cfg(windows)]
fn current_environment() -> Result<HashMap<String, String>, String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{TOKEN_DUPLICATE, TOKEN_QUERY},
        System::{
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };
    // bInherit=false rebuilds from current Windows configuration, including user
    // overrides, combined PATH and profile variables, rather than DevHub's snapshot.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY | TOKEN_DUPLICATE,
            &mut token,
        ) == 0
        {
            return Err(format!(
                "读取当前用户失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        let mut block = null_mut();
        let ok = CreateEnvironmentBlock(&mut block, token, 0);
        let error = std::io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(format!("读取当前环境变量失败：{error}"));
        }
        let mut environment = HashMap::new();
        let mut cursor = block.cast::<u16>();
        while *cursor != 0 {
            let mut len = 0;
            while *cursor.add(len) != 0 {
                len += 1;
            }
            let entry = String::from_utf16_lossy(std::slice::from_raw_parts(cursor, len));
            if let Some((key, value)) = entry.split_once('=') {
                if !key.is_empty() {
                    environment.insert(key.to_uppercase(), value.to_string());
                }
            }
            cursor = cursor.add(len + 1);
        }
        DestroyEnvironmentBlock(block);
        Ok(environment)
    }
}

#[cfg(not(windows))]
fn current_environment() -> Result<HashMap<String, String>, String> {
    Err("目录速达仅支持 Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(expression: &str) -> DirectoryTarget {
        DirectoryTarget {
            expression: expression.into(),
            scope: None,
            member: None,
        }
    }

    #[test]
    fn expands_case_insensitive_nested_references_and_reports_missing_or_cycles() {
        let environment = HashMap::from([
            ("ROOT".into(), "D:\\中文 空格".into()),
            ("CHILD".into(), "%Root%\\child".into()),
        ]);
        assert_eq!(
            expand("%child%\\sub", &environment, &mut vec![]).unwrap(),
            "D:\\中文 空格\\child\\sub"
        );
        assert!(expand("%MISSING%", &environment, &mut vec![])
            .unwrap_err()
            .contains("不存在"));
        let environment = HashMap::from([("A".into(), "%B%".into()), ("B".into(), "%A%".into())]);
        assert!(expand("%A%", &environment, &mut vec![])
            .unwrap_err()
            .contains("循环"));
    }

    #[test]
    fn paths_are_checked_without_executing_commands_or_creating_directories() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let expression = format!("\"{}\"", root.display());
        assert!(
            resolve_with(&target(&expression), &HashMap::new()).unwrap()[0]
                .error
                .is_none()
        );
        assert!(path_error(&root.join("Cargo.toml").to_string_lossy())
            .unwrap()
            .contains("文件"));
        assert!(path_error(
            &root
                .join("devhub-no-such-directory-fixture")
                .to_string_lossy()
        )
        .unwrap()
        .contains("不存在"));
        assert!(path_error("cmd /c echo test").unwrap().contains("完整目录"));
    }

    #[test]
    fn path_list_deduplicates_and_preserves_member_identity_after_reordering() {
        let root = env!("CARGO_MANIFEST_DIR").to_string();
        let child = Path::new(&root).join("src").to_string_lossy().into_owned();
        let environment = HashMap::from([("PATH".into(), format!("{root};;{child};{root};"))]);
        let results = resolve_with(&target("%PATH%"), &environment).unwrap();
        assert_eq!(results.len(), 2);
        let selected = results[1].target.clone();
        let environment = HashMap::from([("PATH".into(), format!("{child};{root}"))]);
        let results = resolve_with(&selected, &environment).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(checked_path(results, &child).unwrap(), normalize(&child));
        assert!(
            checked_path(resolve_with(&target(&root), &environment).unwrap(), &child)
                .unwrap_err()
                .contains("改变")
        );
    }

    #[cfg(windows)]
    #[test]
    fn fresh_windows_environment_contains_profile_and_temp() {
        // This process-only variable must not enter a newly built Windows block.
        const PROCESS_ONLY: &str = "DEVHUB_DIRECTORY_TEST_PROCESS_ONLY_27DFA8";
        std::env::set_var(PROCESS_ONLY, "stale-process-value");
        let environment = current_environment().unwrap();
        std::env::remove_var(PROCESS_ONLY);
        assert!(!environment.contains_key(PROCESS_ONLY));
        assert!(environment.contains_key("USERPROFILE"));
        let result = resolve_with(&target("%temp%"), &environment).unwrap();
        assert!(result[0].error.is_none(), "{:?}", result[0].error);
        assert!(
            resolve_with(&target("known:desktop"), &environment).unwrap()[0]
                .path
                .is_some()
        );
    }

    #[cfg(windows)]
    #[test]
    fn scoped_variable_uses_its_saved_value_instead_of_a_user_override() {
        let environment = current_environment().unwrap();
        for scope in [EnvironmentScope::User, EnvironmentScope::System] {
            let saved = environment::read_variable(scope, "TEMP").unwrap();
            let expected = if saved.value_type == 2 {
                expand(&saved.value, &environment, &mut vec![]).unwrap()
            } else {
                saved.value
            };
            let mut request = target("%TEMP%");
            request.scope = Some(scope);
            assert_eq!(
                resolve_with(&request, &environment).unwrap()[0]
                    .path
                    .as_deref(),
                Some(normalize(&expected).as_str())
            );
        }
    }
}
