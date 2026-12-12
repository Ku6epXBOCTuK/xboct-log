Move an attachment to another task. The attachment keeps its id, its uri and its
history, only the task it belongs to changes, so links, ref_id values and
resources keep working. A soft-deleted attachment can be moved too, and it lands
on the target task restored, with deleted_at cleared: that is the way to bring a
deleted file back onto a different task. The file is not copied, the bytes stay
where they are, so the move works even when the file is already gone from the
media folder. Fails when the target is the task the attachment is already on,
when the target does not exist or is deleted, and when the attachment_id is
unknown. Use attachments_copy when the file should stay on the source task as
well. Returns: {item, previous_task_id, was_deleted} - item is the attachment on
its new task, previous_task_id is the task it left, was_deleted tells whether it
was soft-deleted before the move.
