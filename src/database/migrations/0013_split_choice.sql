-- Acervus Finance schema v13 (Windows 0.17.2): a payment's split chosen in
-- the web app on an interest-only loan, kept as recorded instead of worked
-- out again. The cloud stores it as mode 'custom' plus `splitChoice`:
--   extra_principal  Extra to capital
--   by_hand          By hand
-- Only on a custom payment, as the cloud requires. Payments from before stay
-- empty: they split as they always did.

ALTER TABLE payments ADD COLUMN split_choice TEXT
    CHECK (split_choice IS NULL OR (split_choice IN ('extra_principal', 'by_hand') AND allocation_mode = 'custom'));
