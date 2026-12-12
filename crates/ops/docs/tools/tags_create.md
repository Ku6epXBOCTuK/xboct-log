Add a tag to the dictionary. Tags are a closed list: tasks_create and
tasks_update accept only names that are in it. Names are trimmed and lowercased.
Calling it on an existing tag changes nothing, and an archived tag is restored.
Returns: the tag - {name, archived, created_at}.
