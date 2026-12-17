use crate::{
    Plan, PlanGroup, PlanRule, ProfileId, Routing, RoutingPatch, RoutingState, StoreError,
    db::sync_rows,
    state::{decode, encode},
};
use rusqlite::{Connection, params, types::Value};

fn state(connection: &Connection) -> Result<RoutingState, StoreError> {
    let mut statement = connection
        .prepare("SELECT mode,profile_id,plan_id,info_pattern FROM routing_state WHERE id=1")?;
    let mut rows = statement.query([])?;
    let row = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    Ok(RoutingState {
        mode: row.get(0)?,
        profile_id: row
            .get::<_, Option<String>>(1)?
            .map(ProfileId::new)
            .transpose()?,
        plan_id: row.get(2)?,
        info_pattern: row.get(3)?,
    })
}

impl Routing<'_> {
    pub fn state(&self) -> Result<RoutingState, StoreError> {
        self.0.read(state)
    }

    pub fn update_state(&self, patch: RoutingPatch) -> Result<RoutingState, StoreError> {
        if let Some(Some(mode)) = &patch.mode
            && !matches!(mode.as_str(), "plan" | "profile")
        {
            return Err(StoreError::Unusable("invalid routing mode".into()));
        }
        self.0.transaction(|transaction| {
            let current = state(transaction)?;
            let next = RoutingState {
                mode: patch.mode.unwrap_or(current.mode),
                profile_id: patch.profile_id.unwrap_or(current.profile_id),
                plan_id: patch.plan_id.unwrap_or(current.plan_id),
                info_pattern: patch.info_pattern.unwrap_or(current.info_pattern),
            };
            transaction.execute(
                "UPDATE routing_state SET mode=?1, profile_id=?2, plan_id=?3, info_pattern=?4,
                    updated_at=?5
                 WHERE id=1 AND (mode, profile_id, plan_id, info_pattern)
                    IS NOT (?1,?2,?3,?4)",
                params![
                    next.mode,
                    next.profile_id.as_ref().map(ProfileId::as_str),
                    next.plan_id,
                    next.info_pattern,
                    self.0.clock.now()
                ],
            )?;
            Ok(next)
        })
    }

    pub fn plans(&self) -> Result<Vec<Plan>, StoreError> {
        self.0.read(|connection| {
            let snapshot = connection.unchecked_transaction()?;
            let mut plans = snapshot.prepare(
                "SELECT id, name, fallback, egress, source_id, rule_providers FROM plans
                 WHERE deleted_at IS NULL ORDER BY position, created_at",
            )?;
            let mut groups = snapshot.prepare(
                "SELECT id, kind, type, name, conditions, options, hidden FROM plan_groups
                 WHERE plan_id=? AND deleted_at IS NULL ORDER BY position",
            )?;
            let mut rules = snapshot.prepare(
                "SELECT id, kind, content, target, enabled FROM plan_rules
                 WHERE plan_id=? AND deleted_at IS NULL ORDER BY position",
            )?;
            let mut result = Vec::new();
            let mut rows = plans.query([])?;
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let groups = groups
                    .query_and_then([&id], |group| {
                        Ok(PlanGroup {
                            id: group.get(0)?,
                            kind: group.get(1)?,
                            group_type: group.get(2)?,
                            name: group.get(3)?,
                            conditions: decode(&group.get::<_, String>(4)?)?,
                            options: decode(&group.get::<_, String>(5)?)?,
                            hidden: group.get(6)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, StoreError>>()?;
                let rules = rules
                    .query_and_then([&id], |rule| {
                        Ok(PlanRule {
                            id: rule.get(0)?,
                            kind: rule.get(1)?,
                            content: decode(&rule.get::<_, String>(2)?)?,
                            target: rule.get(3)?,
                            enabled: rule.get(4)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, StoreError>>()?;
                result.push(Plan {
                    source_id: row.get(4)?,
                    rule_providers: decode(&row.get::<_, String>(5)?)?,
                    id,
                    name: row.get(1)?,
                    fallback: row.get(2)?,
                    egress: decode(&row.get::<_, String>(3)?)?,
                    groups,
                    rules,
                });
            }
            Ok(result)
        })
    }

    pub fn put_plan(&self, plan: &Plan) -> Result<(), StoreError> {
        let mut groups: Vec<Vec<Value>> = Vec::new();
        for (position, group) in plan.groups.iter().enumerate() {
            if !matches!(group.kind.as_str(), "builtin" | "region" | "custom") {
                return Err(StoreError::Unusable("invalid group kind".into()));
            }
            groups.push(vec![
                group.id.clone().into(),
                group.kind.clone().into(),
                group.group_type.clone().into(),
                group.name.clone().into(),
                encode(&group.conditions)?.into(),
                encode(&group.options)?.into(),
                group.hidden.into(),
                (position as i64).into(),
            ]);
        }
        let mut rules: Vec<Vec<Value>> = Vec::new();
        for (position, rule) in plan.rules.iter().enumerate() {
            if !matches!(
                rule.kind.as_str(),
                "service" | "category" | "domain" | "ip" | "raw"
            ) {
                return Err(StoreError::Unusable("invalid rule kind".into()));
            }
            rules.push(vec![
                rule.id.clone().into(),
                (position as i64).into(),
                rule.enabled.into(),
                rule.kind.clone().into(),
                encode(&rule.content)?.into(),
                rule.target.clone().into(),
            ]);
        }
        let egress = encode(&plan.egress)?;
        let providers = encode(&plan.rule_providers)?;
        self.0.transaction(|transaction| {
            let now = self.0.clock.now();
            transaction.execute(
                "INSERT INTO plans(id,name,fallback,egress,position,created_at,updated_at,source_id,rule_providers)
                 VALUES (?1,?2,?3,?4,(SELECT COALESCE(MAX(position)+1,0) FROM plans),?5,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET
                    name=?2, fallback=?3, egress=?4, updated_at=?5, source_id=?6, rule_providers=?7, deleted_at=NULL
                 WHERE (name,fallback,egress,source_id,rule_providers,deleted_at) IS NOT (?2,?3,?4,?6,?7,NULL)",
                params![plan.id, plan.name, plan.fallback, egress, now, plan.source_id, providers],
            )?;
            let parent = Some(("plan_id", plan.id.as_str()));
            sync_rows(
                transaction,
                "plan_groups",
                &[
                    "id",
                    "kind",
                    "type",
                    "name",
                    "conditions",
                    "options",
                    "hidden",
                    "position",
                ],
                &groups,
                now,
                parent,
                false,
            )?;
            sync_rows(
                transaction,
                "plan_rules",
                &["id", "position", "enabled", "kind", "content", "target"],
                &rules,
                now,
                parent,
                false,
            )?;
            Ok(())
        })?;
        self.0.policy_changes.send_replace(());
        Ok(())
    }

    pub fn delete_plan(&self, id: &str) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "UPDATE plans SET deleted_at=?1,updated_at=?1 WHERE id=?2 AND deleted_at IS NULL",
                params![self.0.clock.now(), id],
            )?;
            Ok(())
        })?;
        self.0.policy_changes.send_replace(());
        Ok(())
    }
}
