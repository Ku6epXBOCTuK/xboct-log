Run several tool calls as one server-side transaction. Each step is {tool, args}
with an exact tool name; the steps run in the given order and share one commit.
A tool with no server state, a meta tool and a nested batch are rejected. A step
can read what an earlier step wrote. Pass at most 32 steps.

To reuse a result, put {"$ref": "0.id"} anywhere in a later step's args: the
number is the earlier step's index in `calls` and the rest is a field path, with
numeric segments for arrays. References only point backwards. An unknown path or
a forward reference fails validation.

The result is {items: [...]} with one result per step, in the same order. Each
result uses the same response limit as a direct call. The first unhandled step
error rolls back every step, including activity and idempotency receipts, and
returns structuredContent.error with the step index, tool, kind and message.
Partial success inside a *_many step is kept, as in a direct call. Events are
published only after the shared commit. Use a normal read first when you need to
branch on its result before writing.
