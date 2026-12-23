use serde_yaml::{Mapping, Value};

/// 深度合并：patch 覆盖 base。map 递归合并，其余类型直接替换。
pub fn deep_merge(base: &mut Mapping, patch: &Mapping) {
    for (k, v) in patch {
        if let Some(existing) = base.get_mut(k) {
            if let (Some(em), Some(pm)) = (existing.as_mapping_mut(), v.as_mapping()) {
                deep_merge(em, pm);
                continue;
            }
        }
        base.insert(k.clone(), v.clone());
    }
}

/// 应用 Clash Verge 风格的 merge 文件:
/// - `prepend-rules` / `append-rules`
/// - `prepend-proxies` / `append-proxies`
/// - `prepend-proxy-groups` / `append-proxy-groups`
/// - 其余键深度合并；`override` 子映射整表深度合并
pub fn apply_merge(base: &mut Mapping, merge: &Mapping) {
    let mut rest = Mapping::new();
    for (k, v) in merge {
        let key = k.as_str().unwrap_or_default();
        match key {
            "prepend-rules" | "prepend-proxies" | "prepend-proxy-groups" => {
                let list_key = key.trim_start_matches("prepend-").to_string();
                prepend_list(base, &list_key, v);
            }
            "append-rules" | "append-proxies" | "append-proxy-groups" => {
                let list_key = key.trim_start_matches("append-").to_string();
                append_list(base, &list_key, v);
            }
            "override" => {
                if let Some(m) = v.as_mapping() {
                    rest_merge(&mut rest, m);
                }
            }
            _ => {
                rest.insert(k.clone(), v.clone());
            }
        }
    }
    deep_merge(base, &rest);
}

fn rest_merge(rest: &mut Mapping, m: &Mapping) {
    deep_merge(rest, m);
}

fn prepend_list(base: &mut Mapping, key: &str, items: &Value) {
    let Some(arr) = items.as_sequence() else { return };
    let key_v = Value::String(key.to_string());
    let existing = base.remove(&key_v).and_then(|v| v.as_sequence().cloned()).unwrap_or_default();
    let mut merged: Vec<Value> = arr.clone();
    merged.extend(existing);
    if !merged.is_empty() {
        base.insert(key_v, Value::Sequence(merged));
    }
}

fn append_list(base: &mut Mapping, key: &str, items: &Value) {
    let Some(arr) = items.as_sequence() else { return };
    let key_v = Value::String(key.to_string());
    let mut merged = base.remove(&key_v).and_then(|v| v.as_sequence().cloned()).unwrap_or_default();
    merged.extend(arr.clone());
    if !merged.is_empty() {
        base.insert(key_v, Value::Sequence(merged));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_yaml::Value;

    fn m(s: &str) -> Mapping {
        serde_yaml::from_str::<Value>(s).unwrap().as_mapping().unwrap().clone()
    }

    #[test]
    fn test_merge() {
        let mut base = m("mixed-port: 7897\nrules:\n  - A\n  - B\nproxy-groups:\n  - name: g1");
        let patch = m("prepend-rules:\n  - C\nmixed-port: 1234\ndns:\n  enable: true");
        apply_merge(&mut base, &patch);
        assert_eq!(base.get(&Value::String("mixed-port".into())).unwrap().as_i64(), Some(1234));
        let rules = base.get(&Value::String("rules".into())).unwrap().as_sequence().unwrap();
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0], Value::String("C".into()));
        assert!(base.get(&Value::String("dns".into())).is_some());
    }
}
