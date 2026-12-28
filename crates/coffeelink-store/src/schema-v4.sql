
CREATE TABLE machines (
  id        TEXT PRIMARY KEY,
  createdAt INTEGER NOT NULL,
  data      TEXT NOT NULL
) STRICT;

CREATE TABLE props (
  machine TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  name    TEXT NOT NULL,
  at      INTEGER NOT NULL,
  kind    TEXT,
  data    TEXT NOT NULL,
  PRIMARY KEY (machine, name)
) STRICT;

CREATE TABLE bean_systems (
  machine TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  idx     INTEGER NOT NULL,
  at      INTEGER NOT NULL,
  data    TEXT NOT NULL,
  PRIMARY KEY (machine, idx)
) STRICT;

CREATE TABLE stats (
  machine TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  id      INTEGER NOT NULL,
  value   INTEGER NOT NULL,
  at      INTEGER NOT NULL,
  PRIMARY KEY (machine, id)
) STRICT;

CREATE TABLE recipes (
  machine   TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  id        TEXT NOT NULL,
  updatedAt INTEGER NOT NULL,
  data      TEXT NOT NULL,
  PRIMARY KEY (machine, id)
) STRICT;

CREATE TABLE meta (
  machine TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  key     TEXT NOT NULL,
  value   TEXT NOT NULL,
  at      INTEGER NOT NULL,
  PRIMARY KEY (machine, key)
) STRICT;

CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  at    INTEGER NOT NULL
) STRICT;

CREATE TABLE bean_images (
  machine TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  id      TEXT NOT NULL,
  mime    TEXT NOT NULL,
  bytes   BLOB NOT NULL,
  at      INTEGER NOT NULL,
  PRIMARY KEY (machine, id)
) STRICT;

CREATE TABLE mcp_tokens (
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL,
  token_hash   TEXT NOT NULL UNIQUE,
  scopes       TEXT NOT NULL,
  created_at   INTEGER NOT NULL,
  last_used_at INTEGER,
  revoked_at   INTEGER
) STRICT;
