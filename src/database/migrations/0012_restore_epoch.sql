-- Acervus Finance schema v12 (B3 W11): the restore counter of the cloud
-- business's copy these books hold (`business.restoreEpoch`, close-out Q7).
-- New clients and cash work carry it to the cloud as `seenEpoch`, taken when
-- they are made. Empty until a copy with the counter arrives: nothing is sent
-- then, as an older server wouldn't know the argument.

ALTER TABLE sync_state ADD COLUMN restore_epoch INTEGER CHECK (restore_epoch >= 0);
