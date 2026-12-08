use xboct_log_core::{AppError, Db, ToolDoc, list_dictionary};

pub const INSTRUCTIONS_BASE: &str = include_str!("../docs/instructions.md");

pub fn tool_doc(name: &str) -> ToolDoc {
    match name {
        "attachments_read" => ToolDoc {
            summary: "Read the file of one attachment, not only its metadata.",
            body: include_str!("../docs/tools/attachments_read.md"),
        },
        "xboct_log_tool_description" => ToolDoc {
            summary: "Get the full description and argument schema of a tool.",
            body: include_str!("../docs/tools/xboct_log_tool_description.md"),
        },
        "xboct_log_call" => ToolDoc {
            summary: "Run a rare tool by name with its arguments.",
            body: include_str!("../docs/tools/xboct_log_call.md"),
        },
        _ => panic!("no documentation for server tool {name}"),
    }
}

pub fn render_tool_doc(doc: ToolDoc, tags_hint: &str) -> String {
    if tags_hint.is_empty() {
        doc.body.to_string()
    } else {
        format!("{}\n\n{}", doc.body, tags_hint)
    }
}

pub async fn active_tags_hint(db: &Db) -> Result<String, AppError> {
    let mut names: Vec<String> = list_dictionary(db)
        .await?
        .into_iter()
        .filter(|tag| !tag.archived)
        .map(|tag| tag.name.into_string())
        .collect();
    names.sort();
    Ok(format!(
        "Active tags ({}): {}. Create a genuinely new one with tags_create {{name: \"...\"}} first, then retry the call.",
        names.len(),
        names.join(", ")
    ))
}

pub fn build_instructions(
    tools: &[(String, String)],
    everyday: &[(String, String)],
    tags_hint: &str,
) -> String {
    let mut text = String::from(INSTRUCTIONS_BASE);
    text.push_str("\n\n");
    text.push_str(tags_hint);
    text.push_str("\n\nAll tool names and their purpose:\n");
    for (name, summary) in tools {
        text.push_str(&format!("- {name}: {summary}\n"));
    }
    text.push_str("\nEveryday tool arguments:\n");
    for (name, arguments) in everyday {
        text.push_str(&format!("- {name}({arguments})\n"));
    }
    text
}

pub const RESOURCES_DESCRIPTION: &str = "Every attachment of the backlog with the uri that holds its bytes. Read it when attachments may have been added or removed since the client connected.";

pub const RESOURCES_TITLE: &str = "Task attachments";

pub const TEMPLATE_TITLE: &str = "Task attachment";

pub const TEMPLATE_DESCRIPTION: &str = "The file of one task attachment, base64-encoded. Take the uri from attachments_list. An attachment is at most 20 MB.";

pub const DOCUMENTS_RESOURCES_DESCRIPTION: &str = "Every document with the uri that holds its Markdown text. Read it when documents may have been added or removed since the client connected.";

pub const DOCUMENTS_RESOURCES_TITLE: &str = "Documents";

pub const DOCUMENT_TEMPLATE_TITLE: &str = "Document";

pub const DOCUMENT_TEMPLATE_DESCRIPTION: &str = "The Markdown text of one document. The key is a 'PREFIX-DOC-NNN' id (e.g. 'BRUL-DOC-1'); the internal id also works.";
