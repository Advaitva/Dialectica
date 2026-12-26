CREATE TABLE agents (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name text NOT NULL, description text NOT NULL, system_prompt text NOT NULL,
  kind text NOT NULL CHECK (kind IN ('openai','anthropic')),
  base_url text NOT NULL, model text NOT NULL, api_key_enc bytea,
  max_tokens int NOT NULL DEFAULT 1500, temperature double precision
);
CREATE UNIQUE INDEX agents_name ON agents (lower(name));
CREATE TABLE channel_agents (
  channel_id uuid NOT NULL REFERENCES channels ON DELETE CASCADE,
  agent_id uuid NOT NULL REFERENCES agents ON DELETE CASCADE,
  PRIMARY KEY (channel_id, agent_id)
);
ALTER TABLE messages
  ALTER COLUMN user_id DROP NOT NULL,
  ADD COLUMN agent_id uuid REFERENCES agents,
  ADD COLUMN invoked_by uuid REFERENCES users,
  ADD COLUMN model text,
  ADD COLUMN status text NOT NULL DEFAULT 'complete',
  DROP CONSTRAINT messages_body_check,
  ADD CHECK (agent_id IS NOT NULL OR char_length(body) BETWEEN 1 AND 8000),
  ADD CHECK (num_nonnulls(user_id, agent_id) = 1);
