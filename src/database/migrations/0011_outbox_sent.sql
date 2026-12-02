-- Acervus Finance schema v11 (B1): when a queued change was handed to the
-- cloud. Set just before it leaves and cleared by whatever answer is written
-- for it. Still set when nothing is on its way means the answer was lost
-- (the app stopped first), so the change is never sent again blindly:
-- `sync::outbox::recover`. Existing rows keep everything they had.

ALTER TABLE outbox ADD COLUMN sent_at TEXT;
