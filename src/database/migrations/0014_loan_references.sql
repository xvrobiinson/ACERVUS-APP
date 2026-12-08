-- Acervus Finance schema v14 (V2 slice 4, owner picks R1–R6 and W1–W3;
-- numbered 13 in pre-release builds, until 0.17.2 took 13 for the split choice):
-- permanent loan references. A client's number ("0128") with its loan
-- counter, and a loan's number for its client with its reference as text
-- ("PA-0128-03"), stored once and never worked out again. Empty until the
-- cloud sends them (a linked business) or this PC numbers its own books
-- (app_settings 'next_client_number'). Older builds ignore the new columns.

ALTER TABLE clients ADD COLUMN client_number INTEGER CHECK (client_number IS NULL OR client_number > 0);
ALTER TABLE clients ADD COLUMN next_loan_number INTEGER CHECK (next_loan_number IS NULL OR next_loan_number > 0);
ALTER TABLE loans ADD COLUMN loan_number INTEGER CHECK (loan_number IS NULL OR loan_number > 0);
ALTER TABLE loans ADD COLUMN ref TEXT;
