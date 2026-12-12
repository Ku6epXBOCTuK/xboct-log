use std::collections::HashSet;

use xboct_log_ops::{DOCUMENTED_NAMES, operation_schema, tool_schema};

use super::*;

#[test]
fn catalog_covers_every_documented_operation() {
    let ops = metadata();
    let names: Vec<&str> = ops.iter().map(|op| op.name).collect();
    let unique: HashSet<&str> = names.iter().copied().collect();
    assert_eq!(unique.len(), names.len(), "operation names are unique");

    for name in DOCUMENTED_NAMES {
        assert!(names.contains(name), "{name} is registered");
    }
    for info in &ops {
        assert!(
            DOCUMENTED_NAMES.contains(&info.name),
            "{} has documentation",
            info.name
        );
        assert!(!info.doc.body.is_empty(), "{} has a description", info.name);
        assert!(!info.doc.summary.is_empty(), "{} has a summary", info.name);
        assert!(
            operation_schema(info.name).is_some(),
            "{} has a schema",
            info.name
        );
        if info.mcp {
            assert!(
                tool_schema(info.name).is_some(),
                "{} has a tool schema",
                info.name
            );
        }
    }
}
