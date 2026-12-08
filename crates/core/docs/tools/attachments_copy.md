Copy an attachment to another task. A new, independent attachment is created
from the same bytes: it has its own id and uri, its own row and its own file, so
deleting, moving or purging one copy does not touch the other. The copy keeps
file_name, mime_type and size of the source and gets the current time as
created_at. The source attachment is not changed in any way. Use
attachments_move when the file belongs to one task and only its task changes.
Fails when the target is the task the attachment is already on, when the target
does not exist or is deleted, and when the file is gone from the media folder.
Returns: {item} - the created attachment - {id, task_id, file_name, mime_type,
size, created_at, uri, missing, deleted_at}.
