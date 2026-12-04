-- Acervus Finance schema v11 (B1): when a queued change was handed to the
-- cloud. Set just before it leaves and cleared by whatever answer is written
-- for it. Still set when nothing is on its way means the answer was lost
-- (the app stopped first), so the change is never sent again blindly:
-- `sync::outbox::recover`. Existing rows keep everything they had.

ALTER TABLE outbox ADD COLUMN sent_at TEXT;

-- Books from 0.16.x had no such mark, and its "Update now" closes the app
-- even with a change on its way (B3 W13, the owner's option B). A waiting
-- change the cloud can't recognise when it comes again (no operation id, no
-- record version: a new loan, capital added or withdrawn, a balance
-- adjustment) may already be in the cloud, so it is kept for review as a lost
-- answer (`{"code":"unknown"}`, as `recover` does), never sent by itself.
-- Its id and arguments stay. Every other waiting change still goes, and the
-- cloud recognises it.
UPDATE outbox SET refused_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), error = '{"code":"unknown"}'
 WHERE refused_at IS NULL AND kind IN ('loans:create', 'money:addCapital', 'money:adjustBalances');
