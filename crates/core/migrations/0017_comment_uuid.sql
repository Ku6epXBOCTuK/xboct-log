CREATE TEMP TABLE comment_uuid_map (
	old_id TEXT PRIMARY KEY,
	new_id TEXT NOT NULL UNIQUE
);

WITH picked AS (
	SELECT id, hex(randomblob(16)) AS raw
	FROM task_comments
	WHERE length(id) = 25
		AND substr(id, 13, 1) = '-'
		AND substr(id, 1, 12) NOT GLOB '*[^0-9a-z]*'
		AND substr(id, 14, 12) NOT GLOB '*[^0-9a-f]*'
)
INSERT INTO comment_uuid_map (old_id, new_id)
SELECT id, lower(
	substr(raw, 1, 8) || '-' ||
	substr(raw, 9, 4) || '-' ||
	'4' || substr(raw, 14, 3) || '-' ||
	substr('89ab', 1 + (unicode(substr(raw, 17, 1)) % 4), 1) || substr(raw, 18, 3) || '-' ||
	substr(raw, 21, 12)
)
FROM picked;

UPDATE task_comments
SET id = (SELECT new_id FROM comment_uuid_map WHERE old_id = task_comments.id)
WHERE id IN (SELECT old_id FROM comment_uuid_map);

UPDATE task_revisions
SET ref_id = (SELECT new_id FROM comment_uuid_map WHERE old_id = task_revisions.ref_id)
WHERE ref_id IN (SELECT old_id FROM comment_uuid_map);

DROP TABLE comment_uuid_map;
