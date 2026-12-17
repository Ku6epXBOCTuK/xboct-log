The page has {total, offset, size, page_size, next_offset?}. total counts all
matches before limit and offset. size is the count returned. page_size is the
requested limit. next_offset is offset + size and appears only when more tasks
match; repeat the call with that offset. MCP trims a page at element boundaries
to about 24 KB, so size can be below page_size. A single element larger than 24
KB still comes whole and the response can exceed the budget.
