use super::*;

pub(crate) fn tool_catalog() -> Vec<OpInfo> {
    let mut infos: Vec<OpInfo> = metadata().into_iter().filter(|info| info.mcp).collect();
    infos.push(OpInfo {
        name: "attachments_read",
        kind: Kind::Query,
        scope: OpScope::State,
        mcp: true,
        webhook: false,
        lazy: true,
        doc: mcp_text::tool_doc("attachments_read"),
    });
    infos
}

pub(crate) fn tool_names() -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = metadata()
        .into_iter()
        .filter(|info| info.mcp)
        .map(|info| (info.name.to_string(), clip(info.doc.summary, 140)))
        .collect();
    for name in [
        "attachments_read",
        "xboct_log_tool_description",
        "xboct_log_call",
    ] {
        names.push((
            name.to_string(),
            clip(mcp_text::tool_doc(name).summary, 140),
        ));
    }
    names.sort_by(|left, right| left.0.cmp(&right.0));
    names
}

pub(crate) fn everyday_arguments() -> Vec<(String, String)> {
    let mut arguments = Vec::new();
    for info in metadata().into_iter().filter(|info| info.mcp && !info.lazy) {
        if let Some((input, _)) = tool_schema(info.name) {
            arguments.push((info.name.to_string(), format_arguments(&input)));
        }
    }
    arguments.sort_by(|left, right| left.0.cmp(&right.0));
    arguments
}

pub(crate) fn format_arguments(schema: &Value) -> String {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return "no arguments".to_string();
    };
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|fields| fields.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    properties
        .iter()
        .map(|(name, property)| {
            let marker = if required.contains(&name.as_str()) {
                "required"
            } else {
                "optional"
            };
            format!(
                "{}: {} [{}]",
                name,
                xboct_log_ops::schema::type_name(property, schema),
                marker
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn catalog_entry(info: &OpInfo, tags_hint: &str) -> Option<CatalogEntry> {
    let (input, _) = match tool_schema(info.name) {
        Some(schema) => schema,
        None if info.name == "attachments_read" => {
            (schema_of::<ReadAttachmentInput>(), Value::Null)
        }
        None => return None,
    };
    let hint = if needs_tags_hint(info.name) {
        tags_hint
    } else {
        ""
    };
    Some(CatalogEntry {
        name: info.name.to_string(),
        summary: info.doc.summary.to_string(),
        body: mcp_text::render_tool_doc(info.doc, hint),
        params: catalog_params(&input),
    })
}

pub(crate) fn needs_tags_hint(name: &str) -> bool {
    matches!(
        name,
        "tasks_create" | "tasks_update" | "tasks_create_many" | "tasks_update_many"
    )
}

pub(crate) fn add_tags_hint(schema: &mut Value, hint: &str) {
    match schema {
        Value::Object(map) => {
            if let Some(properties) = map.get_mut("properties").and_then(Value::as_object_mut)
                && let Some(tags) = properties.get_mut("tags").and_then(Value::as_object_mut)
                && let Some(description) = tags.get("description").and_then(Value::as_str)
            {
                let augmented = format!("{description}\n\n{hint}");
                tags.insert("description".to_string(), Value::String(augmented));
            }
            for value in map.values_mut() {
                add_tags_hint(value, hint);
            }
        }
        Value::Array(items) => {
            for item in items {
                add_tags_hint(item, hint);
            }
        }
        _ => {}
    }
}

pub(crate) fn catalog_params(schema: &Value) -> Vec<CatalogParam> {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|fields| fields.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    properties
        .iter()
        .map(|(name, property)| CatalogParam {
            name: name.clone(),
            required: required.contains(&name.as_str()),
            description: property
                .get("description")
                .and_then(Value::as_str)
                .map(|text| clip(text, 160))
                .unwrap_or_default(),
        })
        .collect()
}

pub(crate) fn brief_description(name: &str, summary: &str) -> String {
    format!(
        "{}. Get the argument schema with xboct_log_tool_description {{query: '{name}'}}.",
        summary.trim_end_matches('.')
    )
}

pub(crate) fn clip(text: &str, limit: usize) -> String {
    let mut clipped = String::new();
    for character in text.chars() {
        if clipped.len() + character.len_utf8() > limit {
            break;
        }
        clipped.push(character);
    }
    if clipped.len() < text.len() {
        clipped.push_str("...");
    }
    clipped
}

pub(crate) fn parse_schema(schema: Value) -> Arc<JsonObject> {
    let schema = xboct_log_ops::schema::publish(schema, xboct_log_ops::schema::Surface::Mcp);
    match schema {
        Value::Object(map) => Arc::new(map),
        _ => Arc::new(JsonObject::new()),
    }
}
