mod requests;
pub use requests::{
    request_skill, resolve_skill_request, RequestReview, SkillChange, SkillDecision, SkillRequest,
};

use super::{
    automatic::{check_device, Tracking},
    crypto::valid_id,
    Session, Status, INCONSISTENT,
};
use crate::{
    profile::{valid_display, Agent, Profile, Workspace},
    skills::CopyStatus,
    storage::safe_name,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

const STALE: &str = "Availability has changed. Refresh the skill and review it again.";
const UNSUPPORTED: &str = "This server needs an update to share skill availability.";
const FRESH_SECONDS: u64 = 15 * 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Placement {
    Linked,
    Managed,
    Absent,
    Conflict,
    ReadOnly,
}

impl Placement {
    fn allows(self, add: bool) -> bool {
        matches!((self, add), (Self::Absent, true) | (Self::Managed, false))
    }
}

fn placement(ws: &Workspace, agent: &Agent, skill: &str) -> Option<Placement> {
    if ws.skill_disabled(skill).unwrap_or(true) {
        return None;
    }
    let selected = ws
        .state
        .ledger
        .links
        .get(skill)
        .is_some_and(|apps| apps.contains(&agent.id));
    match ws.applied_skill_status(agent, skill)? {
        CopyStatus::SharedLink => Some(Placement::Linked),
        CopyStatus::Managed if agent.enabled && selected => Some(Placement::Managed),
        CopyStatus::Managed => Some(Placement::ReadOnly),
        CopyStatus::Missing if !selected => Some(Placement::Absent),
        _ if agent.enabled || selected => Some(Placement::Conflict),
        _ => None,
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillAgent {
    pub id: String,
    pub name: String,
    pub skills: BTreeMap<String, Placement>,
}

fn inventory(ws: &Workspace, approved: &BTreeSet<String>) -> Vec<SkillAgent> {
    ws.state
        .setup
        .agents
        .values()
        .filter_map(|agent| {
            if agent.skills.is_none() || !safe_name(&agent.id) || !valid_display(&agent.name) {
                return None;
            }
            let skills: BTreeMap<_, _> = approved
                .iter()
                .filter_map(|id| Some((id.clone(), placement(ws, agent, id)?)))
                .collect();
            (!skills.is_empty()).then(|| SkillAgent {
                id: agent.id.clone(),
                name: agent.name.clone(),
                skills,
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct Report {
    device: String,
    version: u64,
    updated: u64,
    payload: String,
}

#[derive(Deserialize)]
struct Reply {
    workspace: String,
    device: String,
    head: u64,
    now: u64,
    reports: Vec<Report>,
    requests: Vec<requests::Envelope>,
}

#[derive(Serialize)]
pub struct Computer {
    pub device: String,
    pub name: String,
    pub updated: Option<u64>,
    pub version: Option<u64>,
    pub stale: bool,
    pub agents: Vec<SkillAgent>,
}

#[derive(Serialize)]
pub struct SkillActivity {
    pub device: String,
    pub head: u64,
    pub reporting: bool,
    pub ready: bool,
    pub supported: bool,
    pub computers: Vec<Computer>,
    pub requests: Vec<SkillRequest>,
}

fn report_context(workspace: &str, device: &str, version: u64) -> String {
    format!("sops:v1:skill-report:{workspace}:{device}:{version}")
}

impl Session<'_> {
    pub(super) fn withdraw_skill_report(&mut self) -> Result<()> {
        self.service.delete(&self.credentials, "skills").context(
            "Reporting is off here. Reconnect to withdraw the last report and requests.",
        )?;
        self.record.connection.withdrawing_skill_report = false;
        self.save()
    }

    fn read_report(&self, report: &Report, approved: &BTreeSet<String>) -> Result<Vec<SkillAgent>> {
        let context = report_context(
            &self.record.connection.workspace,
            &report.device,
            report.version,
        );
        let text = self.credentials.open(&context, &report.payload)?;
        let mut agents: Vec<SkillAgent> = serde_json::from_slice(&text)?;
        let mut ids = BTreeSet::new();
        for agent in &mut agents {
            ensure!(
                safe_name(&agent.id) && valid_display(&agent.name) && ids.insert(agent.id.clone()),
                "{INCONSISTENT}"
            );
            agent.skills.retain(|id, _| approved.contains(id));
        }
        agents.retain(|a| !a.skills.is_empty());
        Ok(agents)
    }

    fn exchange(
        &self,
        status: &Status,
        reporting: bool,
        approved: &BTreeSet<String>,
        ws: &Workspace,
    ) -> Result<Reply> {
        let reply: Reply = if reporting {
            let context = report_context(&status.workspace, &status.device, status.head);
            let clear = serde_json::to_vec(&inventory(ws, approved))?;
            ensure!(
                clear.len() <= 65536 - 40,
                "There are too many shared skills and apps for one report."
            );
            let payload = self.credentials.seal(&context, &clear)?;
            self.service.post(
                &self.credentials,
                "skills",
                &json!({"version":status.head,"payload":payload}),
            )?
        } else {
            self.service.get(&self.credentials, "skills")?
        };
        ensure!(
            reply.workspace == status.workspace
                && reply.device == status.device
                && reply.head == status.head,
            "{STALE}"
        );
        Ok(reply)
    }

    fn activity(&mut self, report: bool) -> Result<SkillActivity> {
        let status = self.status()?;
        let conn = &self.record.connection;
        let ws = self.profile.inspect_state()?;
        let tracking = Tracking::load(&ws, &status.device);
        let approved = tracking.skill_ids(&ws, conn);
        let current = tracking.ready(conn)
            && conn.applied == Some(status.head)
            && ws.state.setup.read_only.is_none();
        let ready = current && !approved.is_empty();
        let mut activity = SkillActivity {
            device: status.device.clone(),
            head: status.head,
            reporting: conn.skill_reporting,
            ready,
            supported: status.skills,
            computers: vec![],
            requests: vec![],
        };
        let reply = if status.skills {
            Some(self.exchange(
                &status,
                report && conn.skill_reporting && current,
                &approved,
                &ws,
            )?)
        } else {
            None
        };
        for member in status.devices.iter().filter(|d| d.device != status.device) {
            let mut computer = Computer {
                device: member.device.clone(),
                name: member.name.clone(),
                updated: None,
                version: None,
                stale: true,
                agents: vec![],
            };
            if let Some(reply) = &reply {
                if let Some(report) = reply.reports.iter().find(|r| {
                    r.device == member.device
                        && r.updated <= reply.now
                        && r.version > 0
                        && r.version <= status.head
                }) {
                    if let Ok(agents) = self.read_report(report, &approved) {
                        computer.agents = agents;
                        computer.updated = Some(report.updated);
                        computer.version = Some(report.version);
                        computer.stale = report.version != status.head
                            || !ready
                            || reply.now - report.updated >= FRESH_SECONDS;
                    }
                }
            }
            activity.computers.push(computer);
        }
        if let Some(reply) = reply {
            for item in reply.requests {
                if let Ok(request) = self.read_skill_request(&item, &status, &ws, &approved) {
                    activity.requests.push(request);
                }
            }
        }
        Ok(activity)
    }
}

fn connect<'a>(profile: &'a Profile, device: &str) -> Result<Session<'a>> {
    let session = Session::start(profile)?;
    check_device(&session.record.connection, device)?;
    Ok(session)
}

pub fn skill_activity(profile: &Profile, device: &str, report: bool) -> Result<SkillActivity> {
    connect(profile, device)?.activity(report)
}

pub fn set_skill_reporting(profile: &Profile, device: &str, enabled: bool) -> Result<()> {
    let mut session = connect(profile, device)?;
    if enabled {
        let status = session.status()?;
        ensure!(status.skills, "{UNSUPPORTED}");
        let ws = profile.inspect_state()?;
        let connection = &session.record.connection;
        let approved = Tracking::load(&ws, device).skill_ids(&ws, connection);
        ensure!(
            connection.applied == Some(status.head) && !approved.is_empty(),
            "Share a skill and review the current version on this computer first."
        );
        session.exchange(&status, true, &approved, &ws)?;
        session.record.connection.skill_reporting = true;
    } else {
        session.record.connection.skill_reporting = false;
        session.record.connection.withdrawing_skill_report = true;
        session.save()?;
        return session.withdraw_skill_report();
    }
    session.record.connection.withdrawing_skill_report = false;
    session.save()
}
