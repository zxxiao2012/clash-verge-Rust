//! 脚本增强（对齐原版 clash-verge-profile-script：boa_engine 执行 JS）
//!
//! 机制: config → JSON → `globalThis.__verge_config__`，注入 console 收集日志，
//! 调用 `main(config, profileName)`，返回值转回 YAML Mapping。
use boa_engine::{js_string, Context, JsResult, JsValue, NativeFunction, Source, property::Attribute};

/// 默认脚本模板（对齐原版 ITEM_SCRIPT）
pub const ITEM_SCRIPT: &str = "// Define main function (script entry)\nfunction main(config) {\n  return config\n}";

const MAX_JSON_SIZE: usize = 10 * 1024 * 1024;

/// 校验脚本是否声明了 main 函数
pub fn validate_script(js: &str) -> Result<(), String> {
    if !js.contains("main") {
        return Err("脚本中未找到 main 函数".into());
    }
    Ok(())
}

struct LogBuffer(std::cell::RefCell<Vec<String>>);

thread_local! {
    static LOG_BUF: LogBuffer = LogBuffer(std::cell::RefCell::new(Vec::new()));
}

fn js_to_display(v: &JsValue, ctx: &mut Context) -> String {
    match v.to_string(ctx) {
        Ok(s) => s.to_std_string_escaped(),
        Err(_) => v.display().to_string(),
    }
}

fn console_push(level: &str, this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = args
        .iter()
        .map(|a| js_to_display(a, ctx))
        .collect::<Vec<_>>()
        .join(" ");
    LOG_BUF.with(|b| {
        let mut buf = b.0.borrow_mut();
        if buf.len() < 200 {
            buf.push(format!("[{level}] {text}"));
        }
    });
    let _ = this;
    Ok(JsValue::undefined())
}

fn c_log(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    console_push("log", this, args, ctx)
}
fn c_info(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    console_push("info", this, args, ctx)
}
fn c_warn(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    console_push("warn", this, args, ctx)
}
fn c_error(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    console_push("error", this, args, ctx)
}
fn c_debug(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    console_push("debug", this, args, ctx)
}

/// 执行脚本链，返回 (新配置, 脚本日志)
/// 单个脚本失败时返回 Err（调用方决定整体回退）
pub fn run_script_chain(
    config: &serde_yaml::Mapping,
    scripts: &[(String, String)], // (脚本名, JS 内容) 按顺序执行
) -> anyhow::Result<(serde_yaml::Mapping, Vec<String>)> {
    let mut current = config.clone();
    let mut all_logs = Vec::new();

    for (name, js) in scripts {
        if js.trim().is_empty() {
            continue;
        }
        let (next, logs) = run_one(&current, js, name)?;
        if let Some(m) = next {
            current = m;
        }
        all_logs.extend(
            logs.into_iter()
                .map(|l| format!("{name}: {l}"))
                .collect::<Vec<_>>(),
        );
    }
    Ok((current, all_logs))
}

fn yaml_to_json(v: &serde_yaml::Value) -> anyhow::Result<serde_json::Value> {
    // 结构化转换（YAML 文本不是合法 JSON，不能走字符串中转）
    Ok(serde_json::to_value(v)?)
}

fn json_to_yaml_mapping(v: serde_json::Value) -> anyhow::Result<serde_yaml::Mapping> {
    if !v.is_object() {
        anyhow::bail!("脚本返回值必须是对象（映射）");
    }
    let s = serde_json::to_string(&v)?;
    let y: serde_yaml::Value = serde_json::from_str(&s)?; // JSON 是合法 YAML
    match y {
        serde_yaml::Value::Mapping(m) => Ok(m),
        _ => anyhow::bail!("脚本返回值必须是对象（映射）"),
    }
}

fn run_one(
    config: &serde_yaml::Mapping,
    js: &str,
    profile_name: &str,
) -> anyhow::Result<(Option<serde_yaml::Mapping>, Vec<String>)> {
    LOG_BUF.with(|b| b.0.borrow_mut().clear());

    // 序列化在 JS 上下文外做，失败可干净返回
    let json = {
        let yaml_val = serde_yaml::Value::Mapping(config.clone());
        let j = yaml_to_json(&yaml_val)?;
        if serde_json::to_string(&j)?.len() > MAX_JSON_SIZE {
            anyhow::bail!("配置超过 10MB 上限");
        }
        j
    };

    let inner = (|| -> JsResult<JsValue> {
        let mut ctx = Context::default();

        // console 注入
        let console = boa_engine::object::JsObject::with_null_proto();
        console.set(js_string!("log"), JsValue::from(NativeFunction::from_fn_ptr(c_log).to_js_function(ctx.realm())), false, &mut ctx)?;
        console.set(js_string!("info"), JsValue::from(NativeFunction::from_fn_ptr(c_info).to_js_function(ctx.realm())), false, &mut ctx)?;
        console.set(js_string!("warn"), JsValue::from(NativeFunction::from_fn_ptr(c_warn).to_js_function(ctx.realm())), false, &mut ctx)?;
        console.set(js_string!("error"), JsValue::from(NativeFunction::from_fn_ptr(c_error).to_js_function(ctx.realm())), false, &mut ctx)?;
        console.set(js_string!("debug"), JsValue::from(NativeFunction::from_fn_ptr(c_debug).to_js_function(ctx.realm())), false, &mut ctx)?;
        ctx.register_global_property(js_string!("console"), console, Attribute::all())?;

        // __verge_config__
        let js_config = JsValue::from_json(&json, &mut ctx)?;
        ctx.register_global_property(js_string!("__verge_config__"), js_config.clone(), Attribute::all())?;

        // 执行脚本（声明 main）
        ctx.eval(Source::from_bytes(js.as_bytes()))?;

        // 调用 main(__verge_config__, profileName)
        let main = ctx.eval(Source::from_bytes(b"typeof main === 'function' ? main : null"))?;
        if main.is_null_or_undefined() {
            return Ok(JsValue::undefined());
        }
        let main_obj = main.as_object().cloned().expect("checked non-null object");
        let name = JsValue::from(js_string!(profile_name));
        main_obj.call(&JsValue::undefined(), &[js_config, name], &mut ctx)
    })();

    let logs = LOG_BUF.with(|b| std::mem::take(&mut *b.0.borrow_mut()));

    match inner {
        Ok(v) if v.is_null_or_undefined() => Ok((None, logs)),
        Ok(v) => {
            let mut conv_ctx = Context::default();
            let json = v
                .to_json(&mut conv_ctx)
                .map_err(|e| anyhow::anyhow!("脚本返回值序列化失败: {e}"))?;
            let m = json_to_yaml_mapping(json)?;
            Ok((Some(m), logs))
        }
        Err(e) => anyhow::bail!("脚本执行失败 ({profile_name}): {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_yaml::Mapping;

    #[test]
    fn test_script_adds_rule() {
        let mut cfg = Mapping::new();
        cfg.insert(serde_yaml::Value::String("port".into()), serde_yaml::Value::Number(7897.into()));
        let js = r#"
function main(config, name) {
  config['mixed-port'] = 7898;
  config['append-tag'] = name;
  return config;
}
"#;
        let (out, logs) = run_script_chain(&cfg, &[("test.js".into(), js.into())]).unwrap();
        assert_eq!(out.get(&serde_yaml::Value::String("port".into())), Some(&serde_yaml::Value::Number(7897.into())));
        assert_eq!(out.get(&serde_yaml::Value::String("mixed-port".into())), Some(&serde_yaml::Value::Number(7898.into())));
        assert_eq!(out.get(&serde_yaml::Value::String("append-tag".into())), Some(&serde_yaml::Value::String("test.js".into())));
        assert!(logs.is_empty());
    }

    #[test]
    fn test_console_logs_collected() {
        let js = r#"
function main(config) {
  console.log("hello", 123);
  return config;
}
"#;
        let (_, logs) = run_script_chain(&Mapping::new(), &[("t".into(), js.into())]).unwrap();
        assert!(logs.iter().any(|l| l.contains("hello 123")));
    }
}
