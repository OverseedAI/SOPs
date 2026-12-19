use super::{
    connect, placement, safe_name, valid_id, Profile, Session, Status, Tracking, Workspace,
    INCONSISTENT, STALE, UNSUPPORTED,
};
use crate::{documents::skill_id, storage::fingerprint};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct Envelope {
    id: String,
    sender: String,
    target: String,
    version: u64,
    created: u64,
    decision: String,
    payload: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillChange {
    pub target: String,
    pub version: u64,
    pub skill: String,
    pub app: String,
    pub add: bool,
}

#[derive(Serialize)]
pub struct SkillRequest {
    pub id: String,
    pub sender: String,
    pub created: u64,
    pub decision: String,
    pub proof: String,
    #[serde(flatten)]
    pub change: SkillChange,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestReview {
    pub token: String,
    pub target_name: String,
    pub app_name: String,
    pub sent: Option<String>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SkillDecision {
    Draft,
    Decline,
    Cancel,
}

fn request_context(workspace: &str, id: &str, sender: &str, target: &str, version: u64) -> String {
    format!("sops:v1:skill-request:{workspace}:{id}:{sender}:{target}:{version}")
}

impl Session<'_> {
    pub(super) fn read_skill_request(
        &self,
        item: &Envelope,
        status: &Status,
        ws: &Workspace,
        approved: &BTreeSet<String>,
    ) -> Result<SkillRequest> {
        ensure!(
            valid_id(&item.id)
                && item.sender != item.target
                && item.version == status.head
                && (item.sender == status.device || item.target == status.device)
                && matches!(item.decision.as_str(), "pending" | "reviewed" | "declined"),
            "{INCONSISTENT}"
        );
        let sender = status
            .devices
            .iter()
            .find(|d| d.device == item.sender)
            .context(STALE)?;
        let target = status
            .devices
            .iter()
            .find(|d| d.device == item.target)
            .context(STALE)?;
        let context = request_context(
            &status.workspace,
            &item.id,
            &item.sender,
            &item.target,
            item.version,
        );
        let clear = self.credentials.open(&context, &item.payload)?;
        let change: SkillChange = serde_json::from_slice(&clear)?;
        ensure!(
            change.target == item.target
                && change.version == item.version
                && safe_name(&change.app)
                && approved.contains(&change.skill),
            "{STALE}"
        );
        let agent = ws
            .state
            .setup
            .agents
            .get(&change.app)
            .filter(|_| item.target == status.device);
        let proof = fingerprint(&(
            &context,
            &change,
            &item.decision,
            item.created,
            sender,
            target,
            agent,
        ))?;
        Ok(SkillRequest {
            id: item.id.clone(),
            sender: item.sender.clone(),
            created: item.created,
            decision: item.decision.clone(),
            proof,
            change,
        })
    }
}

pub fn request_skill(
    profile: &Profile,
    device: &str,
    change: &SkillChange,
    token: Option<&str>,
) -> Result<RequestReview> {
    let mut session = connect(profile, device)?;
    ensure!(
        !session.record.connection.withdrawing_skill_report,
        "Finish withdrawing the last report before sending a new request."
    );
    let activity = session.activity(false)?;
    ensure!(activity.supported, "{UNSUPPORTED}");
    ensure!(activity.ready && activity.head == change.version, "{STALE}");
    let computer = activity
        .computers
        .iter()
        .find(|c| c.device == change.target && !c.stale)
        .context(STALE)?;
    let agent = computer
        .agents
        .iter()
        .find(|a| a.id == change.app)
        .context(STALE)?;
    let state = agent.skills.get(&change.skill).context(STALE)?;
    ensure!(
        state.allows(change.add),
        "This copy can’t be changed from here. Check it on the other computer."
    );
    ensure!(
        !activity.requests.iter().any(|r| r.sender == device
            && r.decision == "pending"
            && r.change.target == change.target
            && r.change.app == change.app
            && r.change.skill == change.skill),
        "You already sent a request for this app. Wait for review or cancel it."
    );
    let workspace = &session.record.connection.workspace;
    let mut review = RequestReview {
        token: fingerprint(&(
            workspace,
            device,
            change,
            &computer.name,
            &agent.name,
            state,
        ))?,
        target_name: computer.name.clone(),
        app_name: agent.name.clone(),
        sent: None,
    };
    if let Some(proof) = token {
        ensure!(proof == review.token, "{STALE}");
        let id = Uuid::new_v4().to_string();
        let context = request_context(workspace, &id, device, &change.target, change.version);
        let payload = session
            .credentials
            .seal(&context, &serde_json::to_vec(change)?)?;
        session.service.post::<serde_json::Value>(
            &session.credentials,
            "skill-requests",
            &json!({"id":id,"version":change.version,"target":change.target,"payload":payload}),
        )?;
        review.sent = Some(id);
    }
    Ok(review)
}

fn draft_targets(ws: &Workspace, change: &SkillChange) -> Result<BTreeSet<String>> {
    ws.writable()?;
    let skill = &change.skill;
    let ledger = &ws.state.ledger;
    ensure!(
        !ledger
            .drafts
            .keys()
            .any(|p| skill_id(p) == Some(skill.as_str()))
            && !ledger.link_drafts.contains_key(skill),
        "Finish the existing draft for this skill first."
    );
    let agent = ws.agent(&change.app)?;
    ensure!(
        placement(ws, agent, skill).is_some_and(|p| p.allows(change.add)),
        "{STALE}"
    );
    let mut targets = ws.link_targets(skill);
    if change.add {
        targets.insert(change.app.clone());
    } else {
        targets.remove(&change.app);
    }
    Ok(targets)
}

pub fn resolve_skill_request(
    profile: &Profile,
    device: &str,
    id: &str,
    decision: SkillDecision,
    proof: &str,
) -> Result<()> {
    let mut session = connect(profile, device)?;
    let activity = session.activity(false)?;
    let request = activity
        .requests
        .into_iter()
        .find(|r| r.id == id && r.proof == proof)
        .context(STALE)?;
    let route = format!("skill-requests/{id}");
    if decision == SkillDecision::Cancel {
        ensure!(
            request.sender == device,
            "Only the sender can cancel this request."
        );
        return session.service.delete(&session.credentials, &route);
    }
    let change = &request.change;
    ensure!(
        change.target == device && request.decision == "pending" && activity.reporting,
        "{STALE}"
    );
    let respond = |answer: &str| -> Result<()> {
        session.service.post::<serde_json::Value>(
            &session.credentials,
            &route,
            &json!({"decision":answer}),
        )?;
        Ok(())
    };
    if decision == SkillDecision::Decline {
        return respond("declined");
    }
    let mut ws = profile.open()?;
    ensure!(
        activity.ready
            && Tracking::load(&ws, device)
                .skill_ids(&ws, &session.record.connection)
                .contains(&change.skill),
        "{STALE}"
    );
    let apps = draft_targets(&ws, change)?;
    respond("reviewed")?;
    ws.set_links(&change.skill, apps).context(
        "Request reviewed. Couldn’t save the draft. Check availability and add the change locally.",
    )
}

#[cfg(test)]
mod tests {
    use super::super::{inventory, Placement};
    use super::*;
    use crate::{
        cloud::Connection,
        profile::SHARED,
        review::{Action, Kind, Options},
        skills::skill_path,
    };
    use std::collections::BTreeMap;

    #[test]
    fn reports_and_requested_copies_stay_scoped_to_the_approved_skill() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let profile = Profile::isolated(dir.path().canonicalize()?)?;
        let mut ws = profile.start(None, "Office", None, None)?;
        let mut codex = ws.agent("codex")?.clone();
        codex.enabled = true;
        codex.create_dirs = true;
        ws.set_agent(codex.clone())?;
        let skill = ws.new_skill("Scenes", "Private description", None)?;
        let private = ws.new_skill("Other", "Another skill", None)?;
        ws.revise(SHARED, Some("First".into()), None)?;
        let initial = ws.review(Options::default())?;
        ws.confirm(initial.options, &initial.token)?;
        let path = skill_path(&skill);
        let connection: Connection = serde_json::from_value(json!({
            "workspace":"workspace","device":"office","applied":1,
            "origin":"https://sync.example.test","pending":false
        }))?;
        assert!(!connection.skill_reporting && !connection.withdrawing_skill_report);
        let files = BTreeMap::from([
            (SHARED.into(), "First".into()),
            (path.clone(), ws.disk(&path)?.unwrap()),
        ]);
        Tracking::load(&ws, "office").received(&mut ws, 1, &files, BTreeMap::new())?;
        let tracking = Tracking::load(&ws, "office");
        let approved = tracking.skill_ids(&ws, &connection);
        assert_eq!(approved, BTreeSet::from([skill.clone()]));
        let change = SkillChange {
            app: codex.id.clone(),
            target: "office".into(),
            version: 1,
            skill: skill.clone(),
            add: true,
        };
        ws.revise(SHARED, Some("Unrelated edit".into()), ws.disk(SHARED)?)?;
        ws.set_links(&private, BTreeSet::from([codex.id.clone()]))?;
        ws.set_links(&skill, draft_targets(&ws, &change)?)?;
        assert!(draft_targets(&ws, &change).is_err());
        assert_eq!(
            json!(inventory(&ws, &approved)),
            json!([
                {"id":"codex","name":"Codex","skills":{"scenes":"absent"}}
            ])
        );
        let options = Options {
            copies_for: Some(skill.clone()),
            ..Default::default()
        };
        let plan = ws.review(options)?;
        assert!(plan.outputs.is_empty() && plan.auto_share.is_empty());
        assert_eq!(plan.links.len(), 1);
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(plan.changes[0].kind, Kind::Skill);
        let copy = plan.changes[0].path.clone();
        assert!(!copy.exists());
        let applied = ws.confirm(plan.options, &plan.token)?;
        assert_eq!(placement(&ws, &codex, &skill), Some(Placement::Managed));
        let restore = ws.review(Options {
            action: Action::Restore,
            receipt: Some(applied.id),
            ..Default::default()
        })?;
        ws.confirm(restore.options, &restore.token)?;
        assert!(!copy.exists() && !codex.output.exists());
        assert_eq!(placement(&ws, &codex, &skill), Some(Placement::Absent));
        assert!(ws.state.ledger.link_drafts.contains_key(&private));
        assert_eq!(ws.content(SHARED)?.as_deref(), Some("Unrelated edit"));
        assert_eq!(ws.disk(SHARED)?.as_deref(), Some("First"));
        std::fs::write(ws.state.setup.root.join(path), "Different")?;
        assert!(tracking.skill_ids(&ws, &connection).is_empty());
        Ok(())
    }
}
