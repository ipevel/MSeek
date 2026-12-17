use super::*;
use serde_json::{Value, json};
use store::State;
mod branch;

const TEMPLATE: &str = "routing-template";

fn bundled() -> Value {
    serde_json::from_str(include_str!("../../../../resources/routing/version.json"))
        .expect("bundled version")
}

fn invalid() -> ProfileError {
    ProfileError::new(ProfileCode::InvalidConfig, "invalid routing plan")
}

impl Core {
    fn template(&self) -> Result<Value, ProfileError> {
        let base = bundled();
        Ok(State(&self.deps.db)
            .get::<Value>(TEMPLATE)?
            .filter(|saved| saved["version"].as_u64() > base["version"].as_u64())
            .unwrap_or(base))
    }
    fn base_plan(&self) -> Result<Plan, ProfileError> {
        let template = self.template()?;
        match template.get("document") {
            Some(document) => plans::from_view(
                "default",
                "默认",
                document,
                json!({}),
                template["providers"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            )
            .ok_or_else(invalid),
            None => Ok(plans::default_plan("默认")),
        }
    }
    fn catalog(&self) -> Result<Vec<Plan>, ProfileError> {
        let mut plans = Routing(&self.deps.db).plans()?;
        if !plans.iter().any(|plan| plan.id == "default") {
            plans.insert(0, self.base_plan()?);
        }
        plans.sort_by_key(|plan| plan.id != "default");
        Ok(plans)
    }
    fn find_plan(&self, id: &str) -> Result<Plan, ProfileError> {
        self.catalog()?
            .into_iter()
            .find(|plan| plan.id == id)
            .ok_or_else(invalid)
    }
    pub(super) fn linked(&self, id: &ProfileId) -> Result<Option<Plan>, ProfileError> {
        Ok(Routing(&self.deps.db)
            .plans()?
            .into_iter()
            .find(|p| p.source_id.as_deref() == Some(id.as_str())))
    }

    pub(super) fn extracted(
        &self,
        profile: &Profile,
        read: &SourceInspection,
    ) -> Result<Option<Plan>, ProfileError> {
        let Some(mut plan) = plans::extract(profile, read) else {
            return Ok(None);
        };
        if let Some(old) = self.linked(&profile.id)? {
            plan.id = old.id;
            for (rule, previous) in plan.rules.iter_mut().zip(old.rules) {
                rule.id = previous.id;
            }
        }
        Ok(Some(plan))
    }

    pub(super) fn unlink(&self, profile: &Profile) -> Result<(), ProfileError> {
        if let Some(mut plan) = self.linked(&profile.id)? {
            let store = Routing(&self.deps.db);
            if self.selected() == plan.id {
                plan.source_id = None;
                plan.name.clone_from(&profile.name);
                store.put_plan(&plan)?;
            } else {
                store.delete_plan(&plan.id)?;
            }
        }
        Ok(())
    }

    pub(super) async fn migrate(&self) -> Result<(), ProfileError> {
        if self.state.borrow().routing.mode.as_deref() != Some("profile") {
            return Ok(());
        }
        let mut state = self.state.borrow().clone();
        let mut selected = None;
        if let Some(profile) = state
            .list
            .profiles
            .iter()
            .find(|p| Some(&p.id) == state.list.active.as_ref())
        {
            selected = self.linked(&profile.id)?;
            if selected.is_none() {
                if !self.deps.backend.core_available() {
                    return Ok(());
                }
                if let Ok(text) = self.effective_text(&profile.id)
                    && let Ok(read) = self
                        .deps
                        .backend
                        .inspect_source(&text, Self::info_filter(&state.routing))
                        .await
                {
                    selected = self.extracted(profile, &read)?;
                    if let Some(plan) = &selected {
                        Routing(&self.deps.db).put_plan(plan)?;
                    }
                    state.inspections.insert(profile.id.clone(), read);
                }
            }
        }
        state.routing.mode = Some("plan".into());
        state.routing.plan_id = Some(selected.map_or_else(|| "default".into(), |p| p.id));
        self.save(state)?;
        Ok(())
    }

    pub(super) fn selected(&self) -> String {
        let state = self.state.borrow();
        state
            .routing
            .plan_id
            .clone()
            .unwrap_or_else(|| "default".into())
    }
    fn editor(&self, plan: &Plan) -> Result<Value, ProfileError> {
        let mut view = plans::view(plan);
        view["readOnly"] = json!(plan.source_id.is_some());
        view["source"] = Value::Null;
        if let Some(id) = &plan.source_id {
            let state = self.state.borrow();
            let name = state
                .list
                .profiles
                .iter()
                .find(|p| p.id.as_str() == id)
                .map_or(&plan.name, |p| &p.name);
            view["name"] = json!(name);
            view["source"] = json!({"id":id,"name":name});
        }
        if let Some(updated) =
            State(&self.deps.db).get::<f64>(&format!("plan-edited:{}", plan.id))?
        {
            view["updated"] = json!(updated);
        }
        Ok(view)
    }
    async fn apply_plan(&self, state: &mut LibraryState, plan: &Plan) -> Result<(), ProfileError> {
        let mut config = self.plan_config(state, plan, None)?;
        state.report = if self.reload_if_running(&mut config).await? {
            self.state.borrow().report.clone()
        } else {
            self.check(&config).await?
        };
        Ok(())
    }
    async fn write_plan(&self, plan: Plan, restore: bool) -> Result<(), ProfileError> {
        let mut state = self.state.borrow().clone();
        if self.selected() == plan.id && !state.list.profiles.is_empty() {
            self.apply_plan(&mut state, &plan).await?;
        }
        Routing(&self.deps.db).put_plan(&plan)?;
        let key = format!("plan-edited:{}", plan.id);
        if restore {
            State(&self.deps.db).delete(&key)?;
        } else {
            State(&self.deps.db).set(&key, &self.deps.db.now())?;
        }
        self.state.send_replace(state);
        Ok(())
    }
    pub(super) async fn select_plan(
        &self,
        id: &str,
        sources: &[String],
    ) -> Result<(), ProfileError> {
        let mut state = self.state.borrow().clone();
        let plan = if id == "subscription" {
            self.linked(state.list.active.as_ref().ok_or_else(invalid)?)?
                .ok_or_else(invalid)?
        } else {
            self.find_plan(id)?
        };
        if !sources.is_empty() {
            if sources.iter().any(|id| {
                !state
                    .list
                    .profiles
                    .iter()
                    .any(|profile| profile.id.as_str() == id)
            }) {
                return Err(invalid());
            }
            for profile in &mut state.list.profiles {
                profile.in_pool = sources.iter().any(|id| profile.id.as_str() == id);
            }
            state.list.active = Some(ProfileId::new(sources[0].clone())?);
        }
        state.routing.mode = Some("plan".into());
        state.routing.plan_id = Some(plan.id.clone());
        state.report = None;
        if !state.list.profiles.is_empty() {
            self.apply_plan(&mut state, &plan).await?;
        }
        if plan.id == "default"
            && !Routing(&self.deps.db)
                .plans()?
                .iter()
                .any(|p| p.id == plan.id)
        {
            Routing(&self.deps.db).put_plan(&plan)?;
        }
        self.save(state)?;
        Ok(())
    }
}

impl Profiles {
    pub async fn check_template(&self, apply: bool) -> Result<String, ProfileError> {
        let core = &self.core;
        let floors = |current: &Value| branch::Floors::new(current, core.deps.clock.now());
        let snapshot = branch::latest(&core.deps.fetcher, &floors(&core.template()?)).await?;
        let version = snapshot.version;
        let mut current = core.template()?;
        if !snapshot.needs_install(&current, &floors(&current)) {
            if apply
                && snapshot.trusted
                && current["version"] == version
                && current["sha256"] == snapshot.digest()
            {
                let _guard = core.lock.lock().await;
                core.migrate().await?;
                if current == core.template()? && current["floor"] != version {
                    current["floor"] = json!(version);
                    State(&core.deps.db).set(TEMPLATE, &current)?;
                }
            }
            return Ok("up to date".into());
        }
        if !apply {
            return Ok(format!("available: {version}"));
        }
        let body = snapshot.fetch(core.deps.fetcher.as_ref()).await?;
        let data: Value = serde_yaml_ng::from_slice(&body).map_err(|_| invalid())?;
        let plan = plans::parse_template("默认", &data).ok_or_else(invalid)?;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let current = core.template()?;
        let floors = floors(&current);
        if !snapshot.needs_install(&current, &floors) {
            return Ok("up to date".into());
        }
        let floor = if snapshot.trusted {
            version
        } else {
            floors.hard
        };
        let saved = json!({"version":version,"floor":floor,"sha256":snapshot.digest(),"generated":snapshot.generated,"document":plans::view(&plan),"providers":plan.rule_providers});
        let state = State(&core.deps.db);
        if state.get::<f64>("plan-edited:default")?.is_none() {
            core.write_plan(plan, true).await?;
        }
        state.set(TEMPLATE, &saved)?;
        Ok(format!("updated to {version}"))
    }
    pub async fn set_enabled(&self, id: &ProfileId, on: bool) -> Result<(), ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let state = core.state.borrow().clone();
        if !state.list.profiles.iter().any(|profile| &profile.id == id) {
            return Err(StoreError::UnknownProfile.into());
        }
        let selected = core.selected();
        let sources: Vec<_> = state
            .list
            .profiles
            .iter()
            .filter(|profile| {
                if &profile.id == id {
                    on
                } else {
                    profile.in_pool
                }
            })
            .map(|profile| profile.id.as_str().to_owned())
            .collect();
        if sources.is_empty() {
            return Err(invalid());
        }
        core.select_plan(&selected, &sources).await
    }
    pub async fn list_plans(&self) -> Result<String, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let plans = core
            .catalog()?
            .iter()
            .map(|plan| core.editor(plan))
            .collect::<Result<Vec<_>, _>>()?;
        let version = core.template()?;
        Ok(json!({"plans":plans,"current":core.selected(),"template":plans::view(&core.base_plan()?),"version":{"version":version["version"],"generated":version["generated"]}}).to_string())
    }
    pub async fn get_plan(&self, id: &str) -> Result<String, ProfileError> {
        let _guard = self.core.lock.lock().await;
        self.core.migrate().await?;
        Ok(self.core.editor(&self.core.find_plan(id)?)?.to_string())
    }
    pub async fn create_plan(&self, name: &str, source: &str) -> Result<String, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        if name.trim().is_empty() {
            return Err(invalid());
        }
        let seed = match source {
            "" => core.base_plan()?,
            ":blank" => plans::blank(core.base_plan()?),
            _ => core.find_plan(source)?,
        };
        let plan = plans::copy_plan(seed, name);
        let id = plan.id.clone();
        core.write_plan(plan, false).await?;
        Ok(id)
    }
    pub async fn update_plan(&self, id: &str, document: &str) -> Result<(), ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let old = core.find_plan(id)?;
        if old.source_id.is_some() {
            return Err(invalid());
        }
        let data: Value = serde_json::from_str(document).map_err(|_| invalid())?;
        let name = if id == "default" {
            &old.name
        } else {
            data["name"]
                .as_str()
                .filter(|name| !name.trim().is_empty())
                .ok_or_else(invalid)?
        };
        let previous = plans::view(&old);
        if previous["groups"] == data["groups"] && previous["rules"] == data["rules"] {
            let name = name.to_owned();
            return core.write_plan(Plan { name, ..old }, false).await;
        }
        let mut plan = plans::from_view(id, name, &data, old.egress, old.rule_providers)
            .ok_or_else(invalid)?;
        for (entry, previous) in plan.rules.iter_mut().zip(old.rules) {
            entry.id = previous.id;
        }
        core.write_plan(plan, false).await
    }
    pub async fn use_plan(&self, id: &str, sources: &[String]) -> Result<(), ProfileError> {
        let _guard = self.core.lock.lock().await;
        self.core.migrate().await?;
        self.core.select_plan(id, sources).await
    }
    pub async fn delete_plan(&self, id: &str) -> Result<(), ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        if id == "default" {
            return Err(invalid());
        }
        if core.find_plan(id)?.source_id.is_some() {
            return Err(invalid());
        }
        if core.selected() == id {
            core.select_plan("default", &[]).await?;
        }
        Routing(&core.deps.db).delete_plan(id)?;
        State(&core.deps.db).delete(&format!("plan-edited:{id}"))?;
        Ok(())
    }
    pub async fn restore_plan(&self) -> Result<(), ProfileError> {
        let _guard = self.core.lock.lock().await;
        self.core.migrate().await?;
        self.core.write_plan(self.core.base_plan()?, true).await
    }
}
