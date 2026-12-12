use serde_json::{Value, json};

pub const RESPONSE_BUDGET_BYTES: usize = 24 * 1024;

fn within_budget(value: &Value) -> bool {
    serde_json::to_string(value).is_ok_and(|json| json.len() <= RESPONSE_BUDGET_BYTES)
}

fn truncate_array(value: &mut Value, key: &str) -> Option<usize> {
    let full = serde_json::to_string(value).ok()?;
    let items = value.get_mut(key)?.as_array_mut()?;
    let lengths = items
        .iter()
        .map(|item| {
            serde_json::to_string(item)
                .map(|json| json.len())
                .unwrap_or(0)
        })
        .collect::<Vec<_>>();
    let overhead = full.len().saturating_sub(lengths.iter().sum::<usize>());
    let mut bytes = overhead;
    let mut keep = 0usize;
    for length in lengths {
        if keep > 0 && bytes.saturating_add(length) > RESPONSE_BUDGET_BYTES {
            break;
        }
        bytes = bytes.saturating_add(length);
        keep += 1;
    }
    items.truncate(keep);
    Some(keep)
}

pub fn mcp_response(value: &mut Value) {
    if within_budget(value) {
        return;
    }
    let mut items_kept = None;
    for key in ["items", "attachments", "links"] {
        let kept = truncate_array(value, key);
        if key == "items" {
            items_kept = kept;
        }
        if within_budget(value) {
            break;
        }
    }
    let Some(keep) = items_kept else {
        return;
    };
    if value.get("size").is_some() {
        value["size"] = json!(keep);
    }
    if value.get("total").is_some() {
        let offset = value.get("offset").and_then(Value::as_i64).unwrap_or(0);
        let next = offset.saturating_add(i64::try_from(keep).unwrap_or(i64::MAX));
        let more = value
            .get("total")
            .is_some_and(|total| total.as_i64().is_some_and(|total| total > next));
        if more {
            value["next_offset"] = json!(next);
        } else if let Some(object) = value.as_object_mut() {
            object.remove("next_offset");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_response_truncates_only_over_budget_lists() {
        let mut small = json!({"items": [{"id": "LOG-1"}], "total": 1, "size": 1});
        mcp_response(&mut small);
        assert_eq!(small["items"].as_array().unwrap().len(), 1);

        let mut big = json!({
            "items": (1..=60)
                .map(|number| json!({"id": format!("LOG-{number}"), "description": "x".repeat(1000)}))
                .collect::<Vec<_>>(),
            "total": 60,
            "offset": 0,
            "size": 60,
            "page_size": 60
        });
        mcp_response(&mut big);
        let size = big["size"].as_u64().unwrap();
        assert!(size > 0 && size < 60);
        assert_eq!(big["items"].as_array().unwrap().len() as u64, size);
        assert_eq!(big["next_offset"], size);
        assert_eq!(big["page_size"], 60);
        assert!(serde_json::to_string(&big).unwrap().len() <= RESPONSE_BUDGET_BYTES);
    }

    #[test]
    fn mcp_response_clears_next_offset_when_the_last_page_is_truncated() {
        let mut page = json!({
            "items": (1..=20)
                .map(|number| json!({"id": number, "description": "x".repeat(2000)}))
                .collect::<Vec<_>>(),
            "total": 1,
            "offset": 0,
            "size": 20,
            "page_size": 20,
            "next_offset": 999
        });
        mcp_response(&mut page);
        assert!(page.get("next_offset").is_none());
        let size = page["size"].as_u64().unwrap();
        assert!(size > 0 && size < 20);
    }

    #[test]
    fn mcp_response_truncates_attachment_lists() {
        let mut reply = json!({
            "id": "LOG-1",
            "attachments": (1..=40)
                .map(|number| json!({"id": format!("ATT-{number}"), "file_name": "x".repeat(1000)}))
                .collect::<Vec<_>>()
        });
        mcp_response(&mut reply);
        let count = reply["attachments"].as_array().unwrap().len();
        assert!(count > 0 && count < 40);
        assert!(serde_json::to_string(&reply).unwrap().len() <= RESPONSE_BUDGET_BYTES);
    }
}
