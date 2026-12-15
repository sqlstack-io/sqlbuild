-- Recall records the run settings each invocation gave, so a later command naming its run starts from them.
ALTER TABLE "recall_invocations" ADD COLUMN IF NOT EXISTS "settings" JSONB;
