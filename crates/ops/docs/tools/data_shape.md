Read the anonymized shape of the whole backlog. Read-only, no arguments. Returns
a version, the min_group threshold and a flat list of facts. Row, deleted and
relation counts are exact. Null, length and value frequencies are omitted when
fewer than min_group rows share them. Domain and buckets facts carry the
code-defined enum values and length bounds even when their counts are
suppressed, so a caller can distribute the exact totals. Text values, names,
tags and ids are never returned. Use it to build a seed profile without copying
records. The threshold is fixed in code and cannot be lowered by a caller.
