List the earlier bodies of a plan note by note_id, newest first, from
text_revisions(entity='plan_note'); deleted notes keep their history. Returns:
{items} - each revision is {id, entity, entity_id, field, body, created_at}.
