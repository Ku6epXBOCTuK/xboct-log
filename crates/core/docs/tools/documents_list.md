List working documents (ADRs, PRDs, architecture, research, workflow notes,
guides, specs) across every project. Each document has its own 'PREFIX-DOC-NNN'
key in its project. Filter with project_id (one id or an array), kind, status, q
(case-insensitive substring in title, key and source_file, never body), title,
title_exact and source_file. Sort with sort (number, key, title, kind, status,
created_at, updated_at, closed_at) and order (asc/desc); dates default to
descending, others to ascending, with key as a stable tie-break. Returns:
{items, total} - total is the count before limit/offset. By default each item
carries short_body (first non-empty line, ~120 chars) instead of the full body;
set include_body or request the body field to get the full text. Use fields to
limit columns (id, project_id, number, key, kind, title, body, short_body,
status, source_file, created_at, updated_at, closed_at, deleted_at); identity
fields are always present and unknown names are ignored. limit defaults to 100
(max 1000); use offset and total to paginate. Soft-deleted documents are hidden
unless include_deleted is true; deleted_only returns only soft-deleted
documents.
