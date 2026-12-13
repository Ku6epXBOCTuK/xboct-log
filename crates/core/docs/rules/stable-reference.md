Task and document references in free text are stored as stable Markdown links. A
reference like 'LOG-1' becomes '[LOG-1](xboctlog://task/PROJECT_ID/1)'; a
document reference 'LOG-DOC-1' becomes
'[LOG-DOC-1](xboctlog://document/PROJECT_ID/1)'. PROJECT_ID is the immutable
project id. The link survives archiving and prefix reuse. Unresolved references
stay plain text. The same URI is accepted as task_id or document_id in tools.
