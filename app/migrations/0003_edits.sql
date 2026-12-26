-- rev advances on every change, so catch-up also sees edits and deletes.
ALTER TABLE messages
  ADD COLUMN rev bigint,
  ADD COLUMN reply_to uuid REFERENCES messages (id),
  ADD COLUMN edited_at timestamptz,
  ADD COLUMN deleted_at timestamptz,
  ADD COLUMN deleted_by uuid REFERENCES users;
UPDATE messages SET rev = seq;
ALTER TABLE messages ALTER COLUMN rev SET NOT NULL, ADD UNIQUE (channel_id, rev);
CREATE TABLE message_revisions (
  message_id uuid NOT NULL REFERENCES messages (id),
  rev bigint NOT NULL,
  body text NOT NULL,
  replaced_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (message_id, rev)
);
