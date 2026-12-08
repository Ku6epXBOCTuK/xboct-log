Create a global plan. name is required; description defaults to an empty string
and status to 'backlog' ('backlog', 'active', 'done', 'cancelled'). Names need
not be unique: several imported markdown files may share one. A short key 'PL-N'
is allocated from a global sequence; change it later with plans_update {key}.
Project prefix PL is reserved for plans. Returns: the created plan with its id
and key.
