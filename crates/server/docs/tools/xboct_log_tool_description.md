Get the full description and argument schema of a tool by exact name, for
example {query: 'tasks_restore'}. An exact name returns only that tool; words
from a name or description return up to 8 matches. Everyday tools already carry
their arguments in the server instructions and do not need this call. Call a
rare tool with xboct_log_call {tool, args}. An empty query lists the catalog in
alphabetical order.
