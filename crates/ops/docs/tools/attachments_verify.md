Check the files of the attachments: which ones are still in the media folder and
which ones are gone. Read-only, soft-deleted attachments are skipped. Returns:
{ok, missing} - ok is the list of attachments still in the media folder, missing
the ones that are gone. Give task_id to check one task only, omit it to check
everything.
