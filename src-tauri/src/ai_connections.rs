//! Read connection information only; never execute credential helpers or expose OAuth tokens.
use crate::settings::{AiConfigTool, AiConnectionMapping};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs::File,
    io::Read,
    path::{Component, Path},
};

#[derive(Serialize)]
pub struct ConnectionKey {
    pub label: String,
    pub value: String,
}
#[derive(Serialize)]
pub struct Connection {
    pub label: String,
    pub base_url: Option<String>,
    pub keys: Vec<ConnectionKey>,
    pub note: Option<String>,
}
#[derive(Serialize)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub connections: Vec<Connection>,
    pub error: Option<String>,
}

pub fn summaries(tools: &[AiConfigTool]) -> Vec<Summary> {
    tools
        .iter()
        .filter(|t| t.edge_visible())
        .map(|tool| {
            let result = read_tool(tool, &|name| std::env::var(name).ok());
            let (connections, error) = match result {
                Ok(rows) => (rows, None),
                Err(error) => (vec![], Some(error)),
            };
            Summary {
                id: tool.id.clone(),
                name: tool.name.clone(),
                connections,
                error,
            }
        })
        .collect()
}

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;
fn string(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}
fn key(label: &str, value: Option<String>) -> Vec<ConnectionKey> {
    value
        .filter(|s| !s.trim().is_empty())
        .map(|value| {
            vec![ConnectionKey {
                label: label.into(),
                value,
            }]
        })
        .unwrap_or_default()
}
fn row(label: &str, base_url: Option<String>, keys: Vec<ConnectionKey>) -> Connection {
    Connection {
        label: label.into(),
        base_url,
        keys,
        note: None,
    }
}

fn read_file(dir: &Path, name: &str) -> Result<Option<Value>, String> {
    let relative = Path::new(name);
    if name.trim().is_empty()
        || relative
            .components()
            .any(|p| !matches!(p, Component::Normal(_) | Component::CurDir))
    {
        return Err("配置文件必须是配置目录内的相对路径".into());
    }
    let file = match File::open(dir.join(relative)) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(format!("无法读取 {name}，请检查文件权限")),
    };
    let mut text = String::new();
    file.take(1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|_| format!("无法读取 {name}，需要 UTF-8 文本"))?;
    if text.len() > 1024 * 1024 {
        return Err(format!("{name} 超过 1 MB，未读取"));
    }
    parse_document(text.trim_start_matches('\u{feff}'), name).map(Some)
}

fn parse_document(text: &str, name: &str) -> Result<Value, String> {
    // Parser errors may include source lines containing secrets. Return only the filename.
    if name.ends_with(".toml") {
        let value: toml::Value =
            toml::from_str(text).map_err(|_| format!("{name} TOML 格式无效"))?;
        serde_json::to_value(value).map_err(|_| format!("{name} 无法解析"))
    } else {
        let text = if name.ends_with(".jsonc") {
            strip_jsonc(text)?
        } else {
            text.to_owned()
        };
        serde_json::from_str(&text).map_err(|_| format!("{name} JSON 格式无效"))
    }
}

// Preserve quoted URLs, escaped quotes and Unicode while removing JSONC comments/trailing commas.
fn strip_jsonc(text: &str) -> Result<String, String> {
    let mut bytes = text.as_bytes().to_vec();
    let mut i = 0;
    let mut quoted = false;
    while i < bytes.len() {
        if quoted {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                quoted = false;
            }
        } else if bytes[i] == b'"' {
            quoted = true;
        } else if bytes[i..].starts_with(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                bytes[i] = b' ';
                i += 1;
            }
            continue;
        } else if bytes[i..].starts_with(b"/*") {
            bytes[i] = b' ';
            bytes[i + 1] = b' ';
            i += 2;
            while i + 1 < bytes.len() && !bytes[i..].starts_with(b"*/") {
                bytes[i] = b' ';
                i += 1;
            }
            if i + 1 >= bytes.len() {
                return Err("JSONC 注释未结束".into());
            }
            bytes[i] = b' ';
            bytes[i + 1] = b' ';
            i += 2;
            continue;
        }
        i += 1;
    }
    quoted = false;
    i = 0;
    while i < bytes.len() {
        if quoted {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                quoted = false;
            }
        } else if bytes[i] == b'"' {
            quoted = true;
        } else if bytes[i] == b',' {
            let mut next = i + 1;
            while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                next += 1;
            }
            if next < bytes.len() && matches!(bytes[next], b'}' | b']') {
                bytes[i] = b' ';
            }
        }
        i += 1;
    }
    String::from_utf8(bytes).map_err(|_| "JSONC 编码无效".into())
}

fn required(dir: &Path, name: &str) -> Result<Value, String> {
    read_file(dir, name)?.ok_or_else(|| format!("未找到 {name}"))
}

fn read_tool(tool: &AiConfigTool, env: Env<'_>) -> Result<Vec<Connection>, String> {
    let dir = Path::new(&tool.config_dir);
    if !dir.is_dir() {
        return Err("配置目录不存在或无法访问".into());
    }
    let reader = if tool.connection_reader.is_empty() {
        tool.id.as_str()
    } else {
        &tool.connection_reader
    };
    match reader {
        "claude" => {
            let config = required(dir, "settings.json")?;
            let mut keys = key(
                "ANTHROPIC_AUTH_TOKEN",
                string(&config["env"]["ANTHROPIC_AUTH_TOKEN"]),
            );
            keys.extend(key(
                "ANTHROPIC_API_KEY",
                string(&config["env"]["ANTHROPIC_API_KEY"]),
            ));
            let mut result = row(
                "全局配置",
                string(&config["env"]["ANTHROPIC_BASE_URL"]),
                keys,
            );
            if config.get("apiKeyHelper").is_some() {
                result.note = Some("配置了动态凭据命令，浮窗不执行该命令".into());
            }
            Ok(vec![result])
        }
        "codex" => {
            let config = read_file(dir, "config.toml")?;
            let auth = read_file(dir, "auth.json")?;
            if config.is_none() && auth.is_none() {
                return Err("未找到 config.toml 或 auth.json".into());
            }
            codex(
                &config.unwrap_or(Value::Null),
                &auth.unwrap_or(Value::Null),
                env,
            )
            .map(|r| vec![r])
        }
        "opencode" => {
            let mut config =
                read_file(dir, "opencode.json")?.unwrap_or(Value::Object(Default::default()));
            if let Some(overlay) = read_file(dir, "opencode.jsonc")? {
                merge_json(&mut config, overlay);
            }
            provider_rows(&config["provider"], "options", env)
        }
        "pi" => {
            let config = required(dir, "models.json")?;
            let auth = read_file(dir, "auth.json")?.unwrap_or(Value::Null);
            let mut rows = provider_rows(&config["providers"], "", env)?;
            for r in &mut rows {
                r.keys = key(
                    "API Key",
                    pi_key(string(&config["providers"][&r.label]["apiKey"]), env),
                );
                if r.keys.is_empty() && auth[&r.label]["type"] == "api_key" {
                    r.keys = key("API Key", pi_key(string(&auth[&r.label]["key"]), env));
                }
            }
            Ok(rows)
        }
        "grok" => {
            let config = required(dir, "user-settings.json")?;
            Ok(vec![generic_row("全局配置", &config, env)])
        }
        "zcode" => {
            let config = required(dir, "v2/provider_config.json")?;
            provider_rows(config.get("providers").unwrap_or(&config), "", env)
        }
        "custom" => custom(
            dir,
            tool.connection_mapping
                .as_ref()
                .ok_or("请在编辑工具中设置读取字段")?,
            env,
        ),
        _ => Err("请在编辑工具中选择读取格式，或指定 Base URL / Key 字段".into()),
    }
}

fn codex(config: &Value, auth: &Value, env: Env<'_>) -> Result<Connection, String> {
    let profile_name = string(&config["profile"]);
    let profile = profile_name
        .as_ref()
        .map(|name| &config["profiles"][name])
        .unwrap_or(&Value::Null);
    if profile_name.is_some() && profile.is_null() {
        return Err("默认 profile 不存在，请检查 config.toml".into());
    }
    let provider_id = string(&profile["model_provider"])
        .or_else(|| string(&config["model_provider"]))
        .unwrap_or_else(|| "openai".into());
    let provider = &config["model_providers"][&provider_id];
    if provider.is_null() && provider_id != "openai" {
        return Err(format!("未找到 provider：{provider_id}"));
    }
    let base_url = string(&provider["base_url"]);
    let mut result = row(&provider_id, base_url, vec![]);
    if let Some(name) = string(&provider["env_key"]) {
        result.keys = key(&format!("环境变量 {name}"), env(&name));
        result.note = Some(if result.keys.is_empty() {
            format!("DevHub 进程中未设置环境变量 {name}")
        } else {
            "环境变量来自 DevHub 启动时的进程环境".into()
        });
    } else if let Some(token) = string(&provider["experimental_bearer_token"]) {
        result.keys = key("Bearer Token", Some(token));
    } else if provider_id == "openai" || provider["requires_openai_auth"] == true {
        if auth["auth_mode"] == "chatgpt"
            || (auth["tokens"].is_object() && string(&auth["OPENAI_API_KEY"]).is_none())
        {
            result.note = Some("使用账号登录，无可展示的 API Key".into());
        } else {
            result.keys = key(
                "OPENAI_API_KEY",
                string(&auth["OPENAI_API_KEY"]).or_else(|| env("OPENAI_API_KEY")),
            );
        }
    } else {
        result.note = Some("该 provider 未配置静态 Key 或环境变量引用".into());
    }
    if let Some(profile) = profile_name {
        result.label = format!("{provider_id} · {profile}");
    }
    Ok(result)
}

fn merge_json(base: &mut Value, overlay: Value) {
    if let (Some(target), Some(source)) = (base.as_object_mut(), overlay.as_object()) {
        for (k, v) in source {
            merge_json(target.entry(k.clone()).or_insert(Value::Null), v.clone());
        }
    } else {
        *base = overlay;
    }
}
fn resolve(value: Option<String>, env: Env<'_>) -> Option<String> {
    value.and_then(|v| {
        if let Some(name) = v.strip_prefix("{env:").and_then(|s| s.strip_suffix('}')) {
            env(name)
        } else if v.starts_with("{file:") || v.starts_with('!') {
            None
        } else {
            Some(v)
        }
    })
}
fn pi_key(value: Option<String>, env: Env<'_>) -> Option<String> {
    resolve(value, env).and_then(|value| {
        if value.contains('_')
            && value
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            env(&value)
        } else {
            Some(value)
        }
    })
}
fn generic_row(label: &str, config: &Value, env: Env<'_>) -> Connection {
    let url = ["baseURL", "baseUrl", "base_url"]
        .iter()
        .find_map(|k| string(&config[*k]));
    let token = ["apiKey", "api_key"]
        .iter()
        .find_map(|k| string(&config[*k]));
    row(
        label,
        resolve(url, env),
        key("API Key", resolve(token, env)),
    )
}
fn provider_rows(providers: &Value, child: &str, env: Env<'_>) -> Result<Vec<Connection>, String> {
    let providers = providers
        .as_object()
        .ok_or("未找到提供商配置，可在编辑工具中指定读取字段")?;
    let rows: Vec<_> = providers
        .iter()
        .filter(|(_, v)| v.is_object())
        .map(|(name, v)| {
            let mut r = generic_row(name, if child.is_empty() { v } else { &v[child] }, env);
            r.note = Some("提供商配置；不代表当前会话选择".into());
            r
        })
        .collect();
    if rows.is_empty() {
        Err("尚未配置提供商".into())
    } else {
        Ok(rows)
    }
}
fn custom(
    dir: &Path,
    mapping: &AiConnectionMapping,
    env: Env<'_>,
) -> Result<Vec<Connection>, String> {
    let config = required(dir, &mapping.file)?;
    let auth = if mapping.key_file.is_empty() || mapping.key_file == mapping.file {
        config.clone()
    } else {
        required(dir, &mapping.key_file)?
    };
    let field = |v: &Value, pointer: &str| -> Result<Option<String>, String> {
        if pointer.is_empty() {
            return Ok(None);
        }
        if !pointer.starts_with('/') {
            return Err("字段路径需要以 / 开头，例如 /env/ANTHROPIC_BASE_URL".into());
        }
        let value = v
            .pointer(pointer)
            .ok_or_else(|| format!("未找到字段 {pointer}"))?;
        if !value.is_string() {
            return Err(format!("字段 {pointer} 必须是文本"));
        }
        Ok(resolve(string(value), env))
    };
    Ok(vec![row(
        "自定义读取",
        field(&config, &mapping.base_url_pointer)?,
        key("API Key", field(&auth, &mapping.key_pointer)?),
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn codex_selects_profile_and_does_not_mix_provider_credentials() {
        let c = parse_document("model_provider='old'\nprofile='work'\n[profiles.work]\nmodel_provider='proxy'\n[model_providers.proxy]\nbase_url='https://proxy/v1'\nenv_key='PROXY_KEY'", "config.toml").unwrap();
        let r = codex(&c, &json!({"OPENAI_API_KEY":"unrelated"}), &|_| None).unwrap();
        assert_eq!(r.base_url.as_deref(), Some("https://proxy/v1"));
        assert!(r.keys.is_empty());
        let r = codex(&c, &Value::Null, &|n| {
            (n == "PROXY_KEY").then(|| "correct".into())
        })
        .unwrap();
        assert_eq!(r.keys[0].value, "correct");
    }
    #[test]
    fn codex_oauth_and_unknown_providers_do_not_expose_tokens() {
        let r = codex(
            &Value::Null,
            &json!({"auth_mode":"chatgpt", "tokens":{"access_token":"secret"}}),
            &|_| Some("old-key".into()),
        )
        .unwrap();
        assert!(r.keys.is_empty());
        assert!(r.note.unwrap().contains("账号登录"));
        assert!(
            codex(&json!({"model_provider":"missing"}), &Value::Null, &|_| {
                None
            })
            .is_err()
        );
        let r = codex(&json!({"model_provider":"local","model_providers":{"local":{"base_url":"http://localhost"}}}), &json!({"OPENAI_API_KEY":"other"}), &|_| None).unwrap();
        assert!(r.keys.is_empty());
    }
    #[test]
    fn jsonc_and_toml_preserve_values_without_leaking_parse_errors() {
        let v = parse_document("{\n//注释\n\"baseURL\":\"https://example.com/a/*b*/\", /* 注释 */ \"apiKey\":\"a\\\"b\",}", "opencode.jsonc").unwrap();
        assert_eq!(v["baseURL"], "https://example.com/a/*b*/");
        assert_eq!(v["apiKey"], "a\"b");
        let e = parse_document("key='SECRET", "config.toml").unwrap_err();
        assert!(!e.contains("SECRET"));
        assert!(parse_document("{/* unterminated", "x.jsonc").is_err());
    }
    #[test]
    fn defaults_and_explicit_deselection_round_trip() {
        let mut t: AiConfigTool = serde_json::from_value(json!({"id":"claude"})).unwrap();
        assert!(t.edge_visible());
        t.show_in_edge_panel = Some(false);
        let t: AiConfigTool = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert!(!t.edge_visible());
        let t: AiConfigTool = serde_json::from_value(json!({"id":"custom"})).unwrap();
        assert!(!t.edge_visible());
    }

    #[test]
    fn providers_merge_jsonc_and_resolve_only_explicit_references() {
        let mut base = json!({"provider":{"one":{"options":{"baseURL":"https://one","apiKey":"old"}},"two":{"options":{"baseURL":"https://two"}}}});
        merge_json(
            &mut base,
            json!({"provider":{"one":{"options":{"apiKey":"{env:TEST_KEY}"}}}}),
        );
        let rows = provider_rows(&base["provider"], "options", &|name| {
            (name == "TEST_KEY").then(|| "resolved".into())
        })
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].base_url.as_deref(), Some("https://one"));
        assert_eq!(rows[0].keys[0].value, "resolved");
        assert!(rows[1].keys.is_empty());
        assert!(resolve(Some("{file:secret.txt}".into()), &|_| None).is_none());
        assert!(pi_key(Some("!print-secret".into()), &|_| None).is_none());
        assert!(pi_key(Some("MISSING_API_KEY".into()), &|_| None).is_none());
        assert_eq!(
            pi_key(Some("TEST_KEY".into()), &|_| Some("resolved".into())).as_deref(),
            Some("resolved")
        );
    }
    #[test]
    fn files_refresh_and_failures_are_isolated() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/ai-edge-tests")
            .join(format!("{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tool = AiConfigTool {
            id: "claude".into(),
            config_dir: dir.to_string_lossy().into(),
            ..Default::default()
        };
        std::fs::write(dir.join("settings.json"), r#"{"env":{"ANTHROPIC_BASE_URL":"https://one","ANTHROPIC_AUTH_TOKEN":"token","ANTHROPIC_API_KEY":"key"}}"#).unwrap();
        let rows = read_tool(&tool, &|_| None).unwrap();
        assert_eq!(rows[0].keys.len(), 2);
        std::fs::write(
            dir.join("settings.json"),
            r#"{"env":{"ANTHROPIC_BASE_URL":"https://two"}}"#,
        )
        .unwrap();
        let rows = read_tool(&tool, &|_| None).unwrap();
        assert_eq!(rows[0].base_url.as_deref(), Some("https://two"));
        assert!(rows[0].keys.is_empty());
        let bad = AiConfigTool {
            config_dir: dir.join("missing").to_string_lossy().into(),
            ..tool.clone()
        };
        let results = summaries(&[bad, tool]);
        assert!(results[0].error.is_some());
        assert!(results[1].error.is_none());
        let mapping = AiConnectionMapping {
            file: "settings.json".into(),
            base_url_pointer: "/env/ANTHROPIC_BASE_URL".into(),
            ..Default::default()
        };
        assert_eq!(
            custom(&dir, &mapping, &|_| None).unwrap()[0]
                .base_url
                .as_deref(),
            Some("https://two")
        );
        assert!(read_file(&dir, "../settings.json").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
