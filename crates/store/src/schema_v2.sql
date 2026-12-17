ALTER TABLE routing_state DROP COLUMN resume_profile;
ALTER TABLE plans ADD COLUMN source_id TEXT;
ALTER TABLE plans ADD COLUMN rule_providers TEXT NOT NULL DEFAULT '{}';
