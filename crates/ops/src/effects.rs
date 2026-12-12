pub use xboct_log_core::effects::*;

use xboct_log_core::ActivityEntry;

use crate::entities::tasks::{BatchItem, BatchOk};

pub fn batch_entries<F>(items: &[BatchItem], fields: F) -> Vec<ActivityEntry>
where
    F: Fn(&BatchOk) -> Vec<String>,
{
    let mut entries = Vec::new();
    for item in items {
        let BatchItem::Ok(item) = item else {
            continue;
        };
        entries.push(xboct_log_core::effects::task(
            item.task.id.clone(),
            fields(item),
            xboct_log_core::effects::values(&item.changes),
        ));
        for file in &item.attachments {
            entries.push(xboct_log_core::effects::attachment(
                &item.task.id,
                &file.file_name,
                file.id.as_str(),
                true,
            ));
        }
        entries.extend(xboct_log_core::effects::released(&item.released));
        entries.extend(xboct_log_core::effects::epics(
            item.closed_epic.as_ref(),
            item.reopened_epic.as_ref(),
        ));
    }
    entries
}
