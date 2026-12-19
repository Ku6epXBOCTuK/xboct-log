CREATE TABLE oauth_requests_new (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    client_id TEXT NOT NULL,
    client_name TEXT NOT NULL,
    redirect_uri TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope = 'mcp'),
    resource TEXT NOT NULL,
    state TEXT,
    code_challenge TEXT NOT NULL,
    code_challenge_method TEXT NOT NULL CHECK (code_challenge_method = 'S256'),
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    decided_at INTEGER,
    decision TEXT CHECK (decision IN ('allow', 'deny')),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

INSERT INTO oauth_requests_new (
    id, user_id, client_id, client_name, redirect_uri, scope, resource,
    state, code_challenge, code_challenge_method, created_at, expires_at,
    decided_at, decision
)
SELECT id, user_id, client_id, client_name, redirect_uri, scope, resource,
       state, code_challenge, code_challenge_method, created_at, expires_at,
       decided_at, decision
FROM oauth_requests;

DROP TABLE oauth_requests;
ALTER TABLE oauth_requests_new RENAME TO oauth_requests;
CREATE INDEX oauth_requests_expires ON oauth_requests (expires_at);

CREATE TABLE oauth_grants_new (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    client_id TEXT NOT NULL,
    client_name TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope = 'mcp'),
    resource TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    revoked_at INTEGER,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

INSERT INTO oauth_grants_new (
    id, user_id, client_id, client_name, scope, resource,
    created_at, last_used_at, revoked_at
)
SELECT id, user_id, client_id, client_name, scope, resource,
       created_at, last_used_at, revoked_at
FROM oauth_grants;

DROP TABLE oauth_grants;
ALTER TABLE oauth_grants_new RENAME TO oauth_grants;
CREATE INDEX oauth_grants_user_client ON oauth_grants (user_id, client_id);
CREATE INDEX oauth_grants_client ON oauth_grants (client_id);

CREATE TABLE oauth_codes_new (
    code_hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    client_id TEXT NOT NULL,
    client_name TEXT NOT NULL,
    redirect_uri TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope = 'mcp'),
    resource TEXT NOT NULL,
    code_challenge TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    consumed_at INTEGER,
    grant_id TEXT,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

INSERT INTO oauth_codes_new (
    code_hash, user_id, client_id, client_name, redirect_uri, scope, resource,
    code_challenge, expires_at, consumed_at, grant_id
)
SELECT code_hash, user_id, client_id, client_name, redirect_uri, scope, resource,
       code_challenge, expires_at, consumed_at, grant_id
FROM oauth_codes;

DROP TABLE oauth_codes;
ALTER TABLE oauth_codes_new RENAME TO oauth_codes;
CREATE INDEX oauth_codes_grant ON oauth_codes (grant_id);

CREATE TABLE oauth_tokens_new (
    token_hash TEXT PRIMARY KEY,
    grant_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    client_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
    scope TEXT NOT NULL CHECK (scope = 'mcp'),
    resource TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER,
    rotated_at INTEGER,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

INSERT INTO oauth_tokens_new (
    token_hash, grant_id, user_id, client_id, kind, scope, resource,
    created_at, expires_at, revoked_at, rotated_at
)
SELECT token_hash, grant_id, user_id, client_id, kind, scope, resource,
       created_at, expires_at, revoked_at, rotated_at
FROM oauth_tokens;

DROP TABLE oauth_tokens;
ALTER TABLE oauth_tokens_new RENAME TO oauth_tokens;
CREATE INDEX oauth_tokens_grant ON oauth_tokens (grant_id);
