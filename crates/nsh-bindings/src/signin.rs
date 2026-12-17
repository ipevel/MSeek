use super::*;

impl Drop for SignInFlow {
    fn drop(&mut self) {
        if let Some(service) = &self.service {
            service.dispose();
        }
    }
}

pub(super) fn service(this: &Instance<SignInFlow>) -> Result<Arc<app::SignInFlow>, String> {
    if this.is_disposed() {
        return Err("cancelled".into());
    }
    this.with(|flow| flow.service.clone())
        .ok_or_else(|| "unavailable".into())
}

impl From<app::Probe> for Probe {
    fn from(probe: app::Probe) -> Self {
        Self {
            origin: probe.origin,
            name: probe.name,
            methods: probe.methods,
            captcha: probe.captcha,
            code_length: probe.code_length.into(),
            provider_id: probe.provider_id,
        }
    }
}

impl From<app::Step> for Step {
    fn from(step: app::Step) -> Self {
        Self {
            kind: match step.kind {
                app::StepKind::TwoFactor => StepKind::TwoFactor,
                app::StepKind::Confirm => StepKind::Confirm,
                app::StepKind::Replace => StepKind::Replace,
            },
            methods: step.methods,
            account: step.account,
            expires_at: step.expires_at,
        }
    }
}

impl From<app::SignedIn> for SignedIn {
    fn from(signed: app::SignedIn) -> Self {
        Self {
            provider: (&signed.provider).into(),
            profiles: ProfilesView {
                rows: signed.profiles.rows.iter().map(Into::into).collect(),
                active: signed.profiles.active,
            },
        }
    }
}
