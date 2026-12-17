#![expect(
    unsafe_code,
    reason = "SQLite has no safe API for registering a scalar function"
)]

use std::{
    borrow::Cow,
    ffi::{c_char, c_int},
    ptr, slice,
};

use icu_casemap::CaseMapper;
use icu_locale_core::langid;
use libsqlite3_sys::{
    SQLITE_DETERMINISTIC, SQLITE_ERROR, SQLITE_NULL, SQLITE_TRANSIENT, SQLITE_UTF8,
    sqlite3_context, sqlite3_create_function_v2, sqlite3_result_error_code,
    sqlite3_result_error_nomem, sqlite3_result_null, sqlite3_result_text64, sqlite3_value,
    sqlite3_value_bytes, sqlite3_value_text, sqlite3_value_type,
};
use sqlx::SqliteConnection;

pub(crate) async fn register(conn: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    let mut handle = conn.lock_handle().await?;
    let db = handle.as_raw_handle().as_ptr();

    // SAFETY: the locked handle keeps db valid for the call, and lower matches the callback ABI.
    let result = unsafe {
        sqlite3_create_function_v2(
            db,
            c"ULOWER".as_ptr(),
            1,
            SQLITE_UTF8 | SQLITE_DETERMINISTIC,
            ptr::null_mut(),
            Some(lower),
            None,
            None,
            None,
        )
    };

    if result != 0 {
        return Err(sqlx::Error::Protocol(format!(
            "registering ULOWER failed with code {result}"
        )));
    }

    Ok(())
}

unsafe extern "C" fn lower(
    context: *mut sqlite3_context,
    _argc: c_int,
    argv: *mut *mut sqlite3_value,
) {
    // SAFETY: SQLite calls a function registered with one argument with a valid argv array.
    let value = unsafe { *argv };

    // SAFETY: value is valid for the callback, so its type can be read.
    let value_type = unsafe { sqlite3_value_type(value) };
    if value_type == SQLITE_NULL {
        // SAFETY: context is valid for the callback and sqlite3_result_null accepts it.
        unsafe { sqlite3_result_null(context) };
        return;
    }

    // SAFETY: value is not SQL NULL, so a null result means SQLite ran out of memory.
    let pointer = unsafe { sqlite3_value_text(value) };
    if pointer.is_null() {
        // SAFETY: context is valid for the callback and sqlite3_result_error_nomem sets an error.
        unsafe { sqlite3_result_error_nomem(context) };
        return;
    }

    // SAFETY: sqlite3_value_text returns text whose byte length is reported by sqlite3_value_bytes.
    let length = unsafe { sqlite3_value_bytes(value) };
    let Ok(length) = usize::try_from(length) else {
        // SAFETY: context is valid for the callback and sqlite3_result_error_code sets an error.
        unsafe { sqlite3_result_error_code(context, SQLITE_ERROR) };
        return;
    };
    // SAFETY: pointer is valid for length bytes while value is alive in this callback.
    let bytes = unsafe { slice::from_raw_parts(pointer, length) };

    let text = String::from_utf8_lossy(bytes);
    let lowered = lowercase(&text);

    // SAFETY: context is valid, lowered stays alive for the call, SQLITE_TRANSIENT copies it.
    unsafe {
        sqlite3_result_text64(
            context,
            lowered.as_ptr().cast::<c_char>(),
            lowered.len() as u64,
            SQLITE_TRANSIENT(),
            SQLITE_UTF8 as u8,
        );
    }
}

fn lowercase(text: &str) -> Cow<'_, str> {
    CaseMapper::new().lowercase_to_string(text, &langid!("und"))
}
