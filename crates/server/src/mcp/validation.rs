use super::*;

pub(crate) fn request_meta(context: &RequestContext<RoleServer>, instance_id: &str) -> RequestMeta {
    let actor = context
        .extensions
        .get::<axum::http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<Option<crate::auth::Authenticated>>())
        .and_then(|auth| auth.as_ref())
        .map(|value| value.actor.clone());
    let client = client_label(context);
    RequestMeta {
        source: ActivitySource::Mcp,
        client,
        actor,
        instance_id: Some(instance_id.to_owned()),
    }
}

pub(crate) fn internal(error: AppError) -> McpError {
    McpError::internal_error(error.message().to_string(), None)
}

pub(crate) fn client_label(context: &RequestContext<RoleServer>) -> Option<String> {
    let info = context.client_info()?;
    let label = if info.version.is_empty() {
        info.name.clone()
    } else {
        format!("{}/{}", info.name, info.version)
    };
    let mut printable = String::with_capacity(label.len());
    let mut spaced = false;
    for character in label.chars() {
        let code = character as u32;
        if code < 0x20 || code == 0x7f {
            if !spaced {
                printable.push(' ');
                spaced = true;
            }
        } else {
            printable.push(character);
            spaced = false;
        }
    }
    let trimmed = printable.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.is_empty() {
        return None;
    }
    let mut units = 0;
    let mut cut = trimmed.len();
    for (index, character) in trimmed.char_indices() {
        units += character.len_utf16();
        if units > CLIENT_LABEL_MAX_LENGTH {
            cut = index;
            break;
        }
    }
    Some(trimmed[..cut].to_string())
}
