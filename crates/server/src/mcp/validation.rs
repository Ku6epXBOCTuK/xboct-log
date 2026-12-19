use super::*;
use xboct_log_core::AuthError;

pub(crate) fn access_for_context(
    context: &RequestContext<RoleServer>,
) -> xboct_log_core::Result<xboct_log_core::Access> {
    context
        .extensions
        .get::<axum::http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<Access>().cloned())
        .ok_or_else(|| AppError::from(AuthError::SignInRequired))
}

pub(crate) fn request_meta(
    context: &RequestContext<RoleServer>,
    instance_id: &str,
    access: &xboct_log_core::Access,
) -> RequestMeta {
    let client = client_label(context);
    crate::auth::request_meta(
        ActivitySource::Mcp,
        client,
        access.actor().cloned(),
        instance_id,
    )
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
