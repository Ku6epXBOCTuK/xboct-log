Remove a soft-deleted attachment for good, now instead of waiting for the
automatic cleanup: the file in the media folder and the row are gone and cannot
be restored. Only works on a soft-deleted attachment. Returns: {id, task_id,
file_name, file_removed} - file_removed is false when the file was already gone
from the media folder.
