use super::*;
use crate::{
    cloud::{file, Record},
    review::Options,
    storage::write_json,
};
use serde_json::json;
use tempfile::{tempdir, TempDir};

const DEVICE: &str = "d48acb55-e976-4612-990a-8e8baaf89692";

fn setup() -> Result<(TempDir, Workspace)> {
    let dir = tempdir()?;
    let profile = Profile::isolated(dir.path().canonicalize()?)?;
    let mut ws = profile.start(None, "Studio", None, None)?;
    let mut agent = ws.agent("codex")?.clone();
    agent.enabled = true;
    agent.create_dirs = true;
    ws.set_agent(agent)?;
    let options = Options {
        targets: BTreeSet::from(["codex".into()]),
        ..Default::default()
    };
    ws.revise(SHARED, Some("Original".into()), None)?;
    let plan = ws.review(options.clone())?;
    ws.confirm(options, &plan.token)?;
    write_json(
        &file(&profile),
        &Record {
            connection: Connection {
                origin: "https://sync.example.test".into(),
                workspace: "4129f12f-1f54-47cd-b000-8ce891889879".into(),
                device: DEVICE.into(),
                pending: false,
                applied: Some(1),
                skill_reporting: false,
                withdrawing_skill_report: false,
            },
            pending: None,
            highest: 1,
        },
    )?;
    Ok((dir, ws))
}

fn approve(ws: &mut Workspace) -> Result<Tracking> {
    let tracking = Tracking::load(ws, DEVICE);
    let targets = tracking.publication_targets(ws)?;
    tracking.received(
        ws,
        1,
        &BTreeMap::from([(SHARED.into(), "Original".into())]),
        targets,
    )?;
    Ok(Tracking::load(ws, DEVICE))
}

#[test]
fn only_confirmed_edits_to_authorized_paths_survive_in_the_queue() -> Result<()> {
    let (_dir, mut ws) = setup()?;
    let profile = ws.profile.clone();
    let settings = preferences(&profile)?;
    assert!(settings.enabled && !settings.ready);
    ws.revise(SHARED, Some("Approved".into()), ws.disk(SHARED)?)?;
    ws.revise("agents/codex/extra.md", Some("Private".into()), None)?;
    assert!(ws.review(Options::default())?.auto_share.is_empty());
    approve(&mut ws)?;
    let plan = ws.review(Options::default())?;
    assert_eq!(json!(plan)["autoShare"], json!([SHARED]));
    assert!(!preferences(&profile)?.queued);
    ws.confirm(plan.options, &plan.token)?;
    drop(ws);
    let mut ws = profile.open()?;
    let tracking = Tracking::load(&ws, DEVICE);
    assert_eq!(
        tracking.queued,
        Hashes::from([(SHARED.into(), hash("Approved"))])
    );
    assert!(!tracking.matches(&BTreeMap::from([(SHARED.into(), "Unreviewed".into())])));
    assert!(
        !Tracking::load(&ws, "another-device")
            .preferences(&local(&profile)?.unwrap())
            .ready
    );
    ws.revise(
        SHARED,
        Some("password = example-only".into()),
        ws.disk(SHARED)?,
    )?;
    assert!(ws.review(Options::default())?.auto_share.is_empty());
    drop(ws);
    assert!(set_automatic(&profile, "another-device", false).is_err());
    assert!(!set_automatic(&profile, DEVICE, false)?.queued);
    assert_eq!(sync(&profile, DEVICE)?.state, SyncState::Off);
    assert!(!set_automatic(&profile, DEVICE, true)?.queued);
    assert_eq!(
        profile.inspect_state()?.disk(SHARED)?.as_deref(),
        Some("Approved")
    );
    Ok(())
}

#[test]
fn clean_incoming_changes_keep_backups_and_never_republish() -> Result<()> {
    let (_dir, mut ws) = setup()?;
    let skill = ws.new_skill("Publish", "Check the release", None)?;
    let path = crate::skills::skill_path(&skill);
    let options = Options {
        targets: BTreeSet::from(["codex".into()]),
        ..Default::default()
    };
    ws.set_links(&skill, options.targets.clone())?;
    let plan = ws.review(options.clone())?;
    ws.confirm(options, &plan.token)?;
    let original = ws.disk(&path)?.unwrap();
    let updated = format!("{original}\nCheck the version.");
    let mut tracking = approve(&mut ws)?;
    tracking.files.insert(path.clone(), hash(&original));
    let files = BTreeMap::from([(SHARED.into(), "Revised".into()), (path, updated.clone())]);
    let next = Edition {
        name: "Desk".into(),
        revision: fingerprint(&files)?,
        files,
    };
    let mut expanded = next.clone();
    expanded
        .files
        .insert("agents/codex/extra.md".into(), "Another note".into());
    expanded.revision = fingerprint(&expanded.files)?;
    assert!(tracking
        .prepare_update(&mut ws, 2, "source", expanded)
        .is_err());
    ws.revise(SHARED, Some("Private draft".into()), ws.disk(SHARED)?)?;
    assert!(tracking
        .prepare_update(&mut ws, 2, "source", next.clone())
        .is_err());
    ws.revise(SHARED, ws.disk(SHARED)?, ws.disk(SHARED)?)?;
    let output = ws.agent("codex")?.output.clone();
    let saved = std::fs::read(&output)?;
    std::fs::write(&output, "")?;
    assert!(tracking
        .prepare_update(&mut ws, 2, "source", next.clone())
        .is_err());
    assert_eq!(ws.disk(SHARED)?.as_deref(), Some("Original"));
    std::fs::write(&output, saved)?;
    let incoming = tracking.prepare_update(&mut ws, 2, "source", next)?;
    assert!(incoming.plan.auto_share.is_empty());
    let receipt = incoming.commit(&mut ws, Some("source"), &incoming.plan.token, || Ok(()))?;
    assert!(receipt.complete);
    assert!(ws
        .backup(&receipt.id)?
        .changes
        .iter()
        .any(|change| change.id == SHARED && change.before.as_deref() == Some("Original")));
    assert_eq!(ws.disk(SHARED)?.as_deref(), Some("Revised"));
    assert_eq!(std::fs::read_to_string(output)?.trim(), "Revised");
    let copy = ws
        .agent("codex")?
        .skills
        .as_ref()
        .unwrap()
        .join(skill)
        .join("SKILL.md");
    assert_eq!(std::fs::read_to_string(copy)?, updated);
    assert!(!preferences(&ws.profile)?.queued);
    Ok(())
}
