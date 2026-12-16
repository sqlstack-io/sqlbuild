-- A server run copy marks the header it writes for an invocation that never recorded one.
ALTER TABLE "recall_invocations" ADD COLUMN IF NOT EXISTS "history_incomplete" BOOLEAN;
