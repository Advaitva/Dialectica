CREATE TABLE channels (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name text NOT NULL UNIQUE,
  description text NOT NULL DEFAULT '',
  last_seq bigint NOT NULL DEFAULT 0
);
CREATE TABLE channel_members (
  channel_id uuid NOT NULL REFERENCES channels ON DELETE CASCADE,
  user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
  PRIMARY KEY (channel_id, user_id)
);
CREATE TABLE messages (
  id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
  channel_id uuid NOT NULL REFERENCES channels,
  seq bigint NOT NULL,
  user_id uuid NOT NULL REFERENCES users,
  client_id uuid NOT NULL,
  body text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 8000),
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, seq),
  UNIQUE (user_id, client_id)
);
