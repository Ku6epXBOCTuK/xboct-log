use std::collections::HashMap;

use serde_json::{Map, Value};

#[derive(Debug)]
pub enum Surface<'a> {
    Mcp,
    OpenApi { defs: &'a mut Map<String, Value> },
}

pub fn deref<'a>(mut schema: &'a Value, root: &'a Value) -> &'a Value {
    loop {
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            let Some(name) = reference.rsplit('/').next() else {
                return schema;
            };
            let Some(target) = root
                .get("$defs")
                .or_else(|| root.get("definitions"))
                .and_then(|defs| defs.get(name))
            else {
                return schema;
            };
            schema = target;
            continue;
        }
        let variants = schema
            .get("anyOf")
            .or_else(|| schema.get("oneOf"))
            .and_then(Value::as_array);
        let Some(variants) = variants else {
            return schema;
        };
        let mut concrete = variants
            .iter()
            .filter(|variant| variant.get("type").and_then(Value::as_str) != Some("null"));
        let (Some(only), None) = (concrete.next(), concrete.next()) else {
            return schema;
        };
        schema = only;
    }
}

pub fn type_name(schema: &Value, root: &Value) -> &'static str {
    let schema = deref(schema, root);
    if let Some(names) = schema.get("type").and_then(Value::as_array)
        && let Some(name) = names
            .iter()
            .filter_map(Value::as_str)
            .find(|name| *name != "null")
    {
        return primitive(name);
    }
    if let Some(name) = schema.get("type").and_then(Value::as_str) {
        return primitive(name);
    }
    let variants = schema
        .get("anyOf")
        .or_else(|| schema.get("oneOf"))
        .and_then(Value::as_array);
    if let Some(variants) = variants {
        for variant in variants {
            let name = type_name(variant, root);
            if name != "value" {
                return name;
            }
        }
    }
    if schema.get("enum").is_some() {
        return "enum";
    }
    "value"
}

fn primitive(name: &str) -> &'static str {
    match name {
        "string" => "string",
        "integer" => "integer",
        "number" => "number",
        "boolean" => "boolean",
        "array" => "array",
        "object" => "object",
        _ => "value",
    }
}

pub fn publish(mut schema: Value, surface: Surface<'_>) -> Value {
    drop_null_defaults(&mut schema);
    if let Value::Object(object) = &mut schema {
        object.remove("$schema");
    }
    let Surface::OpenApi { defs } = surface else {
        return schema;
    };
    let Value::Object(object) = &mut schema else {
        return schema;
    };
    let Some(Value::Object(local)) = object.remove("$defs") else {
        return schema;
    };
    let mut names = HashMap::new();
    for (name, definition) in &local {
        let target = match defs.get(name) {
            None => name.clone(),
            Some(existing) if existing == definition => name.clone(),
            Some(_) => {
                let mut index = 2;
                loop {
                    let candidate = format!("{name}{index}");
                    match defs.get(&candidate) {
                        None => break candidate,
                        Some(existing) if existing == definition => break candidate,
                        Some(_) => index += 1,
                    }
                }
            }
        };
        names.insert(name.clone(), target);
    }
    for (name, mut definition) in local {
        rewrite_refs(&mut definition, &names);
        defs.insert(names[&name].clone(), definition);
    }
    for nested in object.values_mut() {
        rewrite_refs(nested, &names);
    }
    schema
}

fn drop_null_defaults(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if object.get("default").is_some_and(Value::is_null) {
                object.remove("default");
            }
            for nested in object.values_mut() {
                drop_null_defaults(nested);
            }
        }
        Value::Array(items) => {
            for item in items {
                drop_null_defaults(item);
            }
        }
        _ => {}
    }
}

fn rewrite_refs(value: &mut Value, names: &HashMap<String, String>) {
    match value {
        Value::Object(object) => {
            if let Some(Value::String(reference)) = object.get_mut("$ref")
                && let Some(name) = reference.strip_prefix("#/$defs/")
                && let Some(target) = names.get(name)
            {
                *reference = format!("#/components/schemas/{target}");
            }
            for nested in object.values_mut() {
                rewrite_refs(nested, names);
            }
        }
        Value::Array(items) => {
            for item in items {
                rewrite_refs(item, names);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deref_follows_a_ref_then_a_nullable_one_of() {
        let root = json!({
            "$defs": {
                "Selection": {"oneOf": [{"type": "string"}, {"type": "array"}]}
            }
        });
        let schema = json!({"anyOf": [{"$ref": "#/$defs/Selection"}, {"type": "null"}]});
        assert_eq!(deref(&schema, &root), &root["$defs"]["Selection"]);
        assert_eq!(type_name(&schema, &root), "string");
    }

    #[test]
    fn type_name_renders_a_multi_variant_union() {
        let schema = json!({"oneOf": [{"type": "null"}, {"type": "integer"}]});
        assert_eq!(type_name(&schema, &schema), "integer");
    }

    #[test]
    fn publish_drops_generated_defaults_on_both_surfaces() {
        let schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": {"value": {"type": ["string", "null"], "default": null}}
        });
        let mcp = publish(schema.clone(), Surface::Mcp);
        assert!(mcp.get("$schema").is_none());
        assert!(mcp["properties"]["value"].get("default").is_none());
        let mut defs = Map::new();
        let openapi = publish(schema, Surface::OpenApi { defs: &mut defs });
        assert_eq!(openapi, mcp);
    }

    #[test]
    fn publish_hoists_defs_and_rewrites_refs() {
        let schema = json!({
            "type": "object",
            "properties": {"status": {"$ref": "#/$defs/Status"}},
            "$defs": {"Status": {"type": "string", "enum": ["open", "done"]}}
        });
        let mut defs = Map::new();
        let openapi = publish(schema, Surface::OpenApi { defs: &mut defs });
        assert!(openapi.get("$defs").is_none());
        assert_eq!(
            openapi["properties"]["status"]["$ref"],
            "#/components/schemas/Status"
        );
        assert_eq!(
            defs["Status"],
            json!({"type": "string", "enum": ["open", "done"]})
        );
    }
}
