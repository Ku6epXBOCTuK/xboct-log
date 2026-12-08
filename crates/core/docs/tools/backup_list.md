List the existing database backups: the auto snapshots taken before MCP writes,
the daily and weekly copies and the manual ones. Returns: {items} newest first,
each item is { kind, name, path, size, mtime }. Restoring is not available here:
the user picks the snapshot on the Backups page of the UI, so name the file they
should restore.
