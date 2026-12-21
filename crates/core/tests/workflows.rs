use anyhow::Result;
use sops_core::{
    cloud,
    documents::{likely_sensitive, valid_source, Edit},
    history::ReceiptAction,
    pairing,
    profile::{Profile, Workspace, POLICY, SHARED},
    review::{Action, Options},
    search::{Scope, SearchFilter},
    skills::skill_path,
};
use std::{collections::BTreeSet, fs};
use tempfile::{tempdir, TempDir};

fn local() -> Result<(TempDir, Workspace)> {
    let dir = tempdir()?;
    let profile = Profile::isolated(dir.path().to_path_buf())?;
    let mut ws = profile.start(None, "Laptop", None, None)?;
    let mut codex = ws.agent("codex")?.clone();
    codex.enabled = true;
    codex.create_dirs = true;
    ws.set_agent(codex)?;
    Ok((dir, ws))
}

fn draft(ws: &mut Workspace, id: &str, text: &str) -> Result<()> {
    ws.edit(&[Edit {
        id: id.into(),
        text: Some(text.into()),
        version: ws.document(id)?.version,
        resolve: false,
    }])?;
    Ok(())
}

fn here() -> Options {
    Options {
        targets: BTreeSet::from(["codex".into()]),
        ..Default::default()
    }
}

#[test]
fn renderer_preserves_source_bytes_and_isolates_memory_and_target_additions() -> Result<()> {
    let dir = tempdir()?;
    let profile = Profile::isolated(dir.path().to_owned())?;
    let folder = dir.path().join("setup");
    fs::create_dir_all(folder.join("shared"))?;
    fs::write(folder.join(SHARED), "# Title\r\n\r\n<!-- keep -->\r\n")?;
    let inspect = profile.inspect(Some(&folder), "Laptop", None)?;
    let mut ws = profile.start(Some(&folder), "Laptop", None, Some(&inspect.fingerprint))?;
    for (id, note) in [
        ("agents/codex/extra.md", "Specific\n"),
        ("hosts/laptop/host.md", "Local\n"),
        ("hosts/laptop/codex.md", "Both"),
    ] {
        draft(&mut ws, id, note)?;
    }
    let from = "agents/codex/extra.md";
    let to = "hosts/laptop/codex.md";
    let before = ws.state.ledger.drafts.clone();
    let original = ws.document(from)?;
    assert!(ws
        .move_passage(from, &original.version, to, 1, "Specific")
        .is_err());
    ws.move_passage(from, &original.version, to, 0, "Specific\n")?;
    assert!(!ws.document(from)?.draft);
    assert_eq!(ws.document(to)?.text, "Both\nSpecific\n");
    let id = ws.undoable_move().unwrap().id.clone();
    assert!(ws.discard(to, &ws.document(to)?.version).is_err());
    assert!(ws.undo_move("expired").is_err());
    ws.undo_move(&id)?;
    assert_eq!(before, ws.state.ledger.drafts);
    let text = ws.preview("codex", "laptop", true)?.text;
    assert_eq!(
        text.split_once("\n\n").unwrap().1,
        "# Title\r\n\r\n<!-- keep -->\r\n\nSpecific\n\nLocal\n\nBoth"
    );
    assert!(!ws.preview("codex", "office", true)?.text.contains("Both"));
    assert!(!ws
        .preview("claude", "laptop", true)?
        .text
        .contains("Specific"));
    draft(&mut ws, POLICY, "No memory\n")?;
    assert_eq!(ws.preview("opencode", "laptop", true)?.sections.len(), 1);
    let sections = ws.preview("codex", "laptop", true)?.sections;
    assert_eq!(sections[1].source, POLICY);
    for id in ws.state.setup.agents.keys() {
        let preview = ws.preview(id, "laptop", true)?;
        for section in &sections {
            assert_eq!(
                section.apps.contains(id),
                preview.sections.iter().any(|s| s.source == section.source)
            );
        }
    }
    assert!(!ws
        .preview("hermes", "laptop", true)?
        .text
        .contains("No memory"));
    assert!(!folder.join("hosts").exists());
    assert_eq!(
        ws.document(SHARED)?.text,
        "# Title\r\n\r\n<!-- keep -->\r\n"
    );
    draft(
        &mut ws,
        SHARED,
        "Use Safari for previews.\nRun tests before pushing.\nAlways verify results.\n",
    )?;
    draft(&mut ws, to, "Use Chrome for previews.\n- Run tests before pushing.\nNever verify results.\n~~~\nNever verify results.\n~~~\n")?;
    let hints = ws.preview("codex", "laptop", true)?.hints;
    assert_eq!(hints.len(), 3);
    assert!(hints[1].repeated && !hints[0].repeated && !hints[2].repeated);
    assert_eq!(hints[0].first.id, SHARED);
    assert_eq!(hints[0].second.id, to);
    assert!(ws.preview("codex", "office", true)?.hints.is_empty());
    Ok(())
}

#[test]
fn changed_files_expire_review_and_repair_keeps_the_personal_copy_recoverable() -> Result<()> {
    let (_dir, mut ws) = local()?;
    let output = ws.agent("codex")?.output.clone();
    draft(&mut ws, SHARED, "Test before shipping.\n")?;
    let first = ws.review(here())?;
    assert!(!ws.state.setup.root.exists() && !output.exists());
    fs::create_dir_all(output.parent().unwrap())?;
    fs::write(&output, "My own notes")?;
    assert!(ws.confirm(here(), &first.token).is_err());
    let blocked = ws.review(here())?;
    assert!(!blocked.can_confirm());
    assert!(ws.confirm(here(), &blocked.token).is_err());
    let sources = ws.review(Options::default())?;
    assert!(ws.confirm(Options::default(), &blocked.token).is_err());
    let saved = ws.confirm(Options::default(), &sources.token)?;
    assert_eq!(saved.paths, [ws.state.setup.root.join(SHARED)]);
    assert_eq!(fs::read_to_string(&output)?, "My own notes");
    assert!(!ws.review(here())?.can_confirm());
    let repair = Options {
        overwrite: BTreeSet::from(["codex".into()]),
        ..here()
    };
    let review = ws.review(repair.clone())?;
    let receipt = ws.confirm(repair, &review.token)?;
    assert_eq!(fs::read_to_string(&output)?, "Test before shipping.\n");
    let restore = Options {
        action: Action::Restore,
        receipt: Some(receipt.id),
        ..Default::default()
    };
    let review = ws.review(restore.clone())?;
    ws.confirm(restore, &review.token)?;
    assert_eq!(fs::read_to_string(output)?, "My own notes");
    assert_eq!(ws.history()?.len(), 3);
    Ok(())
}

#[test]
fn saved_instructions_adopt_existing_outputs_without_consuming_drafts() -> Result<()> {
    let (_dir, mut ws) = local()?;
    let source = ws.state.setup.root.join(SHARED);
    let output = ws.agent("codex")?.output.clone();
    fs::create_dir_all(source.parent().unwrap())?;
    fs::create_dir_all(output.parent().unwrap())?;
    fs::write(&source, "Saved")?;
    fs::write(&output, "Existing")?;
    draft(&mut ws, SHARED, "Private")?;
    let skill = ws.new_skill("Checklist", "Keep private", None)?;
    ws.set_links(&skill, BTreeSet::from(["codex".into()]))?;
    let drafts = ws.state.ledger.drafts.clone();
    let links = ws.state.ledger.link_drafts.clone();
    let mut options = Options {
        saved_instructions: true,
        ..here()
    };
    assert!(!ws.review(options.clone())?.can_confirm());
    options.overwrite.insert("codex".into());
    let plan = ws.review(options.clone())?;
    assert_eq!(plan.changes.len(), 1);
    assert!(plan.links.is_empty() && plan.auto_share.is_empty());
    assert!(ws.confirm(here(), &plan.token).is_err());
    let receipt = ws.confirm(options, &plan.token)?;
    assert_eq!(fs::read_to_string(&output)?, "Saved");
    assert_eq!(receipt.paths, [output]);
    let profile = ws.profile.clone();
    drop(ws);
    let ws = profile.inspect_state()?;
    assert_eq!(ws.state.ledger.drafts, drafts);
    assert_eq!(ws.state.ledger.link_drafts, links);
    assert!(ws.status(ws.agent("codex")?).verified);
    assert!(ws.review(here())?.can_confirm());
    Ok(())
}

#[test]
fn retired_review_actions_are_rejected() {
    for action in ["publish", "update"] {
        assert!(serde_json::from_value::<Options>(serde_json::json!({
            "action": action,
            "targets": ["codex"]
        }))
        .is_err());
    }
}

#[test]
fn legacy_checkout_profile_can_restore_published_and_updated_sources() -> Result<()> {
    let dir = tempdir()?;
    let profile = Profile::isolated(dir.path().to_path_buf())?;
    let folder = dir.path().join("setup");
    fs::create_dir_all(folder.join("shared"))?;
    fs::create_dir(folder.join(".git"))?;
    let head = folder.join(".git/HEAD");
    fs::write(&head, "ref: refs/heads/main\n")?;
    let source = folder.join(SHARED);
    fs::write(&source, "Original\n")?;
    let inspection = profile.inspect(Some(&folder), "Office", None)?;
    let ws = profile.start(Some(&folder), "Office", None, Some(&inspection.fingerprint))?;
    let profile = ws.profile.clone();
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(profile.path())?)?;
    drop(ws);
    let commit = "a".repeat(40);
    state["setup"]["git"] = serde_json::json!(true);
    state["ledger"]["published"] = serde_json::json!(&commit);
    state["ledger"]["pending"] = serde_json::json!({ SHARED: "Older edit" });
    state["ledger"]["pendingPush"] = serde_json::json!(&commit);
    fs::write(profile.path(), serde_json::to_vec(&state)?)?;

    let mut ws = profile.open()?;
    for (label, action) in [
        ("publish", ReceiptAction::Publish),
        ("update", ReceiptAction::Update),
    ] {
        draft(&mut ws, SHARED, "Changed\n")?;
        let plan = ws.review(Options::default())?;
        let receipt = ws.confirm(Options::default(), &plan.token)?;
        let path = profile
            .data
            .join("history")
            .join(&receipt.id)
            .join("receipt.json");
        let mut legacy = serde_json::to_value(&receipt)?;
        legacy["action"] = serde_json::json!(label);
        legacy["commit"] = serde_json::json!(&commit);
        legacy["pushed"] = serde_json::json!(label == "publish");
        fs::write(path, serde_json::to_vec(&legacy)?)?;
        let saved = ws
            .history()?
            .into_iter()
            .find(|saved| saved.id == receipt.id)
            .unwrap();
        assert_eq!(saved.action, action);
        assert_eq!(saved.commit.as_deref(), Some(commit.as_str()));

        let options = Options {
            action: Action::Restore,
            receipt: Some(saved.id),
            ..Default::default()
        };
        assert_eq!(fs::read_to_string(&source)?, "Changed\n");
        let plan = ws.review(options.clone())?;
        assert_eq!(
            ws.confirm(options, &plan.token)?.action,
            ReceiptAction::Restore
        );
        assert_eq!(fs::read_to_string(&source)?, "Original\n");
    }
    drop(ws);
    let reopened = profile.open()?;
    assert_eq!(reopened.state.ledger.pending_push, Some(commit));
    assert_eq!(fs::read_to_string(head)?, "ref: refs/heads/main\n");
    Ok(())
}

#[test]
fn external_source_edit_and_stale_client_do_not_replace_a_saved_draft() -> Result<()> {
    let (_dir, mut ws) = local()?;
    let edit = Edit {
        id: SHARED.into(),
        text: Some("Other editor".into()),
        version: ws.document(SHARED)?.version,
        resolve: false,
    };
    draft(&mut ws, SHARED, "My draft")?;
    assert!(ws.edit(&[edit]).is_err());
    fs::create_dir_all(ws.state.setup.root.join("shared"))?;
    fs::write(ws.state.setup.root.join(SHARED), "New original")?;
    let profile = ws.profile.clone();
    drop(ws);
    let reopened = profile.open()?;
    let doc = reopened.document(SHARED)?;
    assert!(doc.conflict);
    assert_eq!(doc.text, "My draft");
    assert_eq!(doc.disk.as_deref(), Some("New original"));
    assert!(!reopened.review(here())?.can_confirm());
    Ok(())
}

#[test]
fn switching_setup_folders_keeps_drafts_history_and_approvals_separate() -> Result<()> {
    let (dir, mut ws) = local()?;
    draft(&mut ws, SHARED, "Original")?;
    let review = ws.review(here())?;
    let receipt = ws.confirm(here(), &review.token)?;
    draft(&mut ws, SHARED, "Private local draft")?;
    let profile = ws.profile.clone();
    drop(ws);

    let folder = dir.path().join("project");
    fs::create_dir_all(folder.join("shared"))?;
    fs::write(folder.join(SHARED), "Original")?;
    let setup = profile.inspect(Some(&folder), "Office", None)?;
    assert!(profile
        .switch(Some(&folder), "Office", None, "expired")
        .is_err());
    let mut other = profile.switch(Some(&folder), "Office", None, &setup.fingerprint)?;
    assert_eq!(other.document(SHARED)?.text, "Original");
    assert!(!other.agent("codex")?.enabled);
    assert!(other.backup(&receipt.id).is_err());
    draft(&mut other, SHARED, "Other setup draft")?;
    drop(other);

    assert!(profile.open().is_err());
    let current = Profile::isolated(dir.path().to_path_buf())?;
    let local = current.inspect(None, "Laptop", None)?;
    assert!(local.returning);
    let original = current.switch(None, "Laptop", None, &local.fingerprint)?;
    assert_eq!(original.document(SHARED)?.text, "Private local draft");
    assert!(original.agent("codex")?.enabled);
    assert_eq!(original.history()?.len(), 1);
    assert_eq!(fs::read_to_string(folder.join(SHARED))?, "Original");
    fs::write(folder.join("agents.toml"), "invalid")?;
    let current = original.profile.clone();
    drop(original);
    #[cfg(target_os = "macos")]
    let folder = fs::canonicalize(&folder)?;
    let again = current.inspect(Some(&folder), "Office", None)?;
    let mut blocked = current.switch(Some(&folder), "Office", None, &again.fingerprint)?;
    assert!(blocked.state.setup.read_only.is_some());
    assert!(draft(&mut blocked, SHARED, "Should not save").is_err());
    assert!(blocked.new_skill("Test", "", None).is_err());
    assert!(blocked.set_agent(blocked.agent("codex")?.clone()).is_err());
    assert_eq!(blocked.document(SHARED)?.text, "Other setup draft");
    Ok(())
}

#[test]
fn linked_skills_do_not_enter_instructions_or_overwrite_local_copies() -> Result<()> {
    let (_dir, mut ws) = local()?;
    draft(&mut ws, SHARED, "Write simply.")?;
    let id = ws.new_skill("Review a change", "Before merging", None)?;
    ws.set_links(&id, BTreeSet::from(["codex".into()]))?;
    assert!(ws.skills()?[0].available_apps.is_empty());
    let mut filter = SearchFilter {
        agent: Some("codex".into()),
        host: Some("laptop".into()),
        scope: Scope::Skills,
    };
    assert_eq!(ws.search("BEFORE MERGING", &filter)?[0].id, skill_path(&id));
    assert!(ws.search("Write simply", &filter)?.is_empty());
    let copy = ws
        .agent("codex")?
        .skills
        .as_ref()
        .unwrap()
        .join(&id)
        .join("SKILL.md");
    let sources = ws.review(Options::default())?;
    assert!(sources
        .changes
        .iter()
        .all(|change| change.path.starts_with(&ws.state.setup.root)));
    ws.confirm(Options::default(), &sources.token)?;
    assert!(!copy.exists());
    assert!(ws.skills()?[0].available_apps.is_empty());
    assert_eq!(ws.search("Before merging", &filter)?.len(), 1);
    filter.agent = Some("claude".into());
    assert!(ws.search("Before merging", &filter)?.is_empty());
    let review = ws.review(here())?;
    ws.confirm(here(), &review.token)?;
    assert_eq!(ws.skills()?[0].available_apps, here().targets);
    assert_eq!(ws.preview("codex", "laptop", false)?.text, "Write simply.");
    assert_eq!(
        fs::read_to_string(&copy)?,
        ws.document(&skill_path(&id))?.text
    );
    ws.change_skill(&id, Some("Inspect a change"))?;
    assert!(ws.document(&skill_path(&id))?.deleted);
    ws.discard_skill("inspect-a-change")?;
    assert!(!ws.document(&skill_path(&id))?.deleted);
    assert!(ws.state.ledger.drafts.is_empty() && ws.state.ledger.link_drafts.is_empty());
    ws.set_links(&id, BTreeSet::new())?;
    let unlink = ws.review(Options::default())?;
    assert_eq!(unlink.links.len(), 1);
    let unlinked = ws.confirm(Options::default(), &unlink.token)?;
    assert!(ws.link_targets(&id).is_empty() && copy.exists());
    assert_eq!(ws.skills()?[0].available_apps, here().targets);
    filter.agent = Some("codex".into());
    assert_eq!(ws.search("Before merging", &filter)?.len(), 1);
    let restore = Options {
        action: Action::Restore,
        receipt: Some(unlinked.id),
        ..Options::default()
    };
    let undo = ws.review(restore.clone())?;
    assert!(undo.changes.is_empty());
    ws.confirm(restore, &undo.token)?;
    assert!(ws.link_targets(&id).contains("codex"));
    fs::write(&copy, "Local changes")?;
    assert!(ws.skills()?[0].available_apps.is_empty());
    let folder = copy.parent().unwrap();
    let compared = ws.compare_skill(&id, folder, "SKILL.md")?;
    assert_eq!(compared.local.as_deref(), Some("Local changes"));
    assert_eq!(compared.shared, ws.content(&skill_path(&id))?);
    assert!(ws
        .compare_skill(&id, &ws.state.setup.root, "SKILL.md")
        .is_err());
    assert!(ws.compare_skill(&id, folder, "../other.md").is_err());
    assert!(!ws.review(here())?.can_confirm());
    ws.change_skill(&id, None)?;
    let sources = ws.review(here())?;
    assert!(sources.can_confirm());
    assert!(sources.retained.contains(folder));
    ws.confirm(here(), &sources.token)?;
    assert!(!ws.state.ledger.copies.contains_key(&copy));
    assert!(ws.review(here())?.can_confirm());
    assert_eq!(fs::read_to_string(copy)?, "Local changes");
    Ok(())
}

#[cfg(unix)]
#[test]
fn existing_skill_links_are_visible_without_becoming_managed_copies() -> Result<()> {
    use sops_core::skills::CopyStatus;
    use std::os::unix::fs::symlink;

    let (dir, mut ws) = local()?;
    let id = "recap";
    let shared = ws.state.setup.root.join("shared/skills/recap");
    fs::create_dir_all(&shared)?;
    fs::write(shared.join("SKILL.md"), "Summarize a meeting")?;
    let other = dir.path().join("other/recap");
    fs::create_dir_all(&other)?;
    fs::write(other.join("SKILL.md"), "Summarize a meeting")?;
    let link = |app: &str| -> Result<_> {
        let folder = ws.agent(app)?.skills.as_ref().unwrap();
        fs::create_dir_all(folder)?;
        Ok(folder.join(id))
    };
    let codex = link("codex")?;
    symlink(&shared, &codex)?;
    symlink(
        "../../../data/workspace/shared/skills/recap",
        link("claude")?,
    )?;
    symlink(&other, link("pi")?)?;
    symlink(dir.path().join("missing"), link("antigravity")?)?;

    let skill = &ws.skills()?[0];
    assert_eq!(
        skill.available_apps,
        BTreeSet::from(["claude".into(), "codex".into()])
    );
    assert!(skill.apps.is_empty() && !skill.edited);
    assert_eq!(skill.copies.len(), 4);
    for copy in &skill.copies {
        let expected = match copy.app.as_deref() {
            Some("codex" | "claude") => CopyStatus::SharedLink,
            _ => CopyStatus::Unavailable,
        };
        assert_eq!(copy.status, expected);
    }
    let mut filter = SearchFilter {
        agent: Some("claude".into()),
        ..Default::default()
    };
    assert_eq!(ws.search("meeting", &filter)?.len(), 1);
    filter.agent = Some("pi".into());
    assert!(ws.search("meeting", &filter)?.is_empty());
    assert!(ws.set_links(id, here().targets).is_err());
    draft(&mut ws, &skill_path(id), "Write a short recap")?;
    let plan = ws.review(Options::default())?;
    assert_eq!(plan.shared_links[id], skill.available_apps);
    fs::remove_file(&codex)?;
    symlink(&other, &codex)?;
    assert!(ws.confirm(Options::default(), &plan.token).is_err());
    fs::remove_file(&codex)?;
    symlink(&shared, &codex)?;
    let plan = ws.review(here())?;
    assert!(plan.links.is_empty() && plan.changes.len() == 1);
    ws.confirm(here(), &plan.token)?;
    assert!(ws.state.ledger.copies.is_empty() && ws.state.ledger.links.is_empty());
    let pause = ws.review(switch_skill(id, false))?;
    assert_eq!(pause.shared_links[id], skill.available_apps);
    ws.confirm(pause.options, &pause.token)?;
    assert!(ws.skills()?[0].available_apps.is_empty());
    assert_eq!(fs::read_link(&codex)?, shared);
    assert!(!codex.join("SKILL.md").exists());
    let resume = ws.review(switch_skill(id, true))?;
    assert_eq!(resume.shared_links[id], skill.available_apps);
    ws.confirm(resume.options, &resume.token)?;
    assert_eq!(ws.skills()?[0].available_apps, skill.available_apps);
    assert_eq!(fs::read_link(&codex)?, shared);
    assert_eq!(
        fs::read_to_string(codex.join("SKILL.md"))?,
        "Write a short recap"
    );
    assert_eq!(
        fs::read_to_string(other.join("SKILL.md"))?,
        "Summarize a meeting"
    );
    Ok(())
}

#[test]
fn nearby_shares_only_explicit_applied_notes_and_rejects_unsafe_inputs() -> Result<()> {
    let (_dir, mut ws) = local()?;
    draft(&mut ws, SHARED, "Public")?;
    draft(&mut ws, "hosts/laptop/host.md", "Local")?;
    let extra = "agents/codex/extra.md";
    draft(&mut ws, extra, "App addition")?;
    let skill = skill_path(&ws.new_skill("Plan", "Choose tasks", None)?);
    let notes = "shared/skills/plan/notes.txt";
    draft(&mut ws, notes, "Read me")?;
    draft(&mut ws, "shared/skills/plan/sample.sh", "echo example")?;
    let plan = ws.review(here())?;
    ws.confirm(here(), &plan.token)?;
    draft(&mut ws, SHARED, "Private draft")?;
    draft(
        &mut ws,
        "hosts/laptop/claude.md",
        "Private draft for another app",
    )?;
    draft(
        &mut ws,
        "shared/skills/plan/private/archive.md",
        "Private draft in an archive",
    )?;
    let filter = SearchFilter {
        agent: Some("codex".into()),
        host: Some("laptop".into()),
        ..Default::default()
    };
    assert_eq!(ws.search("private draft", &filter)?.len(), 1);
    assert_eq!(
        ws.search("private draft", &SearchFilter::default())?.len(),
        2
    );
    assert_eq!(ws.search("Read me", &SearchFilter::default())?[0].id, notes);
    draft(
        &mut ws,
        "hosts/laptop/codex.md",
        "api_key = \"fictional-value-do-not-copy\"",
    )?;
    assert!(ws
        .search("fictional-value", &SearchFilter::default())?
        .is_empty());
    let content = pairing::available(&ws.profile, &BTreeSet::new())?;
    assert_eq!(content.files.len(), 1);
    assert_eq!(content.files[SHARED], "Public");
    let permitted = BTreeSet::from([extra.to_owned(), skill, notes.to_owned()]);
    assert_eq!(
        pairing::choices(&ws.profile)?
            .into_iter()
            .collect::<BTreeSet<_>>(),
        permitted
    );
    let selected = pairing::available(&ws.profile, &permitted)?;
    assert_eq!(selected.files.len(), 4);
    assert_eq!(selected.files[notes], "Read me");
    for path in [
        "hosts/laptop/host.md",
        "shared/skills/plan/sample.sh",
        notes,
        POLICY,
    ] {
        assert!(pairing::available(&ws.profile, &BTreeSet::from([path.into()])).is_err());
    }
    assert!(likely_sensitive(
        "api_key = \"fictional-value-do-not-copy\""
    ));
    assert!(likely_sensitive(&format!("SOPS1-{}", "a".repeat(48))));
    let invitation = ws.state.setup.root.join("shared/skills/plan/owner.md");
    let err = cloud::invite_file(&ws.profile, true, &invitation)
        .err()
        .unwrap();
    assert!(err.to_string().contains("outside your SOPs setup"));
    assert!(!invitation.exists());
    for id in [
        "shared/skills/a/../../../test.md",
        "shared/skills/b/.git/hooks/setup.sh",
        "hosts/CON/codex.md",
        "hosts/desk/../bad.md",
        "shared/skills/a/auth.json",
    ] {
        assert!(!valid_source(id));
    }
    Ok(())
}

#[test]
fn prompts_survive_reopening_without_becoming_agent_or_sync_files() -> Result<()> {
    use sops_core::prompts::{PromptChange::*, PromptEdit};

    let (_dir, ws) = local()?;
    let profile = ws.profile.clone();
    let original = fs::read(profile.path())?;
    let available = pairing::choices(&profile)?;
    let before = ws.prompts()?;
    let edit = PromptEdit {
        id: None,
        title: "  Trim a recording  ".into(),
        text: "🎬 Keep the jump cut. \n\nUse A & B + C?\n".into(),
    };
    ws.change_prompt(
        &before.version,
        Checkpoint {
            edit: Some(edit.clone()),
        },
    )?;
    drop(ws);

    let ws = profile.open()?;
    let recovered = ws.prompts()?;
    assert_eq!(recovered.library.draft.as_ref().unwrap().text, edit.text);
    assert!(recovered.library.matches("jump cut").is_empty());
    let saved = ws.change_prompt(&recovered.version, Save { edit: edit.clone() })?;
    assert!(saved.library.draft.is_none());
    let hit = &saved.library.matches("JUMP CUT")[0];
    assert_eq!(hit.title, "Trim a recording");
    let id = hit.id.to_string();
    assert_eq!(saved.compose(&saved.version, &id, "  ")?, edit.text);
    let once = saved.compose(&saved.version, &id, "Clip 42")?;
    assert_eq!(once, format!("{}\n\nClip 42", edit.text));
    assert!(saved.compose(&before.version, &id, "other").is_err());
    assert!(ws
        .change_prompt(&before.version, Trash { id: id.clone() })
        .is_err());
    assert!(ws
        .change_prompt(&saved.version, Delete { id: id.clone() })
        .is_err());
    let pinned = ws.change_prompt(
        &saved.version,
        Pin {
            id: id.clone(),
            pinned: true,
        },
    )?;
    let mut revised = edit;
    revised.id = Some(id.clone());
    revised.title = "Rough cut".into();
    let updated = ws.change_prompt(&pinned.version, Save { edit: revised })?;
    assert!(updated.library.find(&id)?.pinned);
    assert_eq!(updated.library.items.len(), 1);
    assert!(ws.search("jump cut", &SearchFilter::default())?.is_empty());
    assert!(ws.applied_skill_files()?.is_empty());
    assert!(ws.review(Options::default())?.changes.is_empty());
    assert_eq!(pairing::choices(&profile)?, available);
    assert_eq!(fs::read(profile.path())?, original);
    assert!(!fs::read_to_string(profile.data.join("prompts.json"))?.contains("Clip 42"));

    let trash = ws.change_prompt(&updated.version, Trash { id: id.clone() })?;
    assert!(trash.library.matches("cut").is_empty());
    assert!(trash.compose(&trash.version, &id, "").is_err());
    let restored = ws.change_prompt(&trash.version, Restore { id: id.clone() })?;
    assert_eq!(restored.library.matches("cut")[0].id, id);
    let trash = ws.change_prompt(&restored.version, Trash { id: id.clone() })?;
    let empty = ws.change_prompt(&trash.version, Delete { id })?;
    assert!(empty.library.items.is_empty());
    let path = profile.data.join("prompts.json");
    let invalid = serde_json::to_vec(&serde_json::json!({
        "items": [&saved.library.items[0], &saved.library.items[0]], "draft":null
    }))?;
    fs::write(&path, &invalid)?;
    assert!(ws
        .change_prompt(&empty.version, Checkpoint { edit: None })
        .is_err());
    assert_eq!(fs::read(path)?, invalid);
    Ok(())
}

#[test]
fn bundled_assets_survive_draft_reopen_apply_removal_and_restore() -> Result<()> {
    let (dir, mut ws) = local()?;
    let folder = dir.path().join("example");
    let asset = "assets/map@2x.png";
    let bytes = [0x89, 0, 0xff, 42];
    fs::create_dir_all(folder.join("assets"))?;
    fs::write(folder.join("SKILL.md"), "# Draw a map")?;
    fs::write(folder.join(asset), bytes)?;
    let id = ws.new_skill("Cartography", "", Some(&folder))?;
    let source = format!("shared/skills/{id}/{asset}");
    let shared = ws.state.setup.root.join(&source);
    let copy = ws
        .agent("codex")?
        .skills
        .as_ref()
        .unwrap()
        .join(&id)
        .join(asset);
    ws.set_links(&id, here().targets)?;
    let profile = ws.profile.clone();
    drop(ws);
    fs::remove_file(folder.join(asset))?;
    let mut ws = profile.open()?;
    let doc = ws.document(&source)?;
    assert!(doc.binary && doc.draft && doc.text.contains("4 bytes"));
    assert!(draft(&mut ws, &source, "wrong format").is_err());
    assert!(!shared.exists() && !copy.exists());
    let plan = ws.review(here())?;
    ws.confirm(here(), &plan.token)?;
    assert_eq!(fs::read(&shared)?, bytes);
    assert_eq!(fs::read(&copy)?, bytes);
    assert!(!pairing::choices(&profile)?.contains(&source));
    ws.change_skill(&id, None)?;
    let plan = ws.review(here())?;
    let removed = ws.confirm(here(), &plan.token)?;
    assert!(!shared.exists() && !copy.exists());
    let restore = Options {
        action: Action::Restore,
        receipt: Some(removed.id),
        ..Default::default()
    };
    let undo = ws.review(restore.clone())?;
    ws.confirm(restore, &undo.token)?;
    assert_eq!(fs::read(&shared)?, bytes);
    assert_eq!(fs::read(copy)?, bytes);
    Ok(())
}

#[test]
fn reviewed_install_binds_the_download_and_preserves_other_drafts() -> Result<()> {
    use sops_core::skills::SkillBundle;

    let (dir, mut ws) = local()?;
    let folder = dir.path().join("example");
    fs::create_dir(&folder)?;
    fs::write(folder.join("SKILL.md"), "# Play a clip")?;
    fs::write(folder.join("clip.mp4"), [0, 1])?;
    draft(&mut ws, SHARED, "Keep this private.")?;
    let other = ws.new_skill("Another", "", None)?;
    ws.set_links(&other, here().targets)?;
    let before = fs::read(ws.profile.path())?;
    let original = SkillBundle::from_folder("Clip", &folder)?;
    let plan = ws.review_install(&original, here().targets)?;
    assert_eq!(plan.changes.len(), 4);
    assert!(plan.outputs.is_empty());
    fs::write(folder.join("clip.mp4"), [0, 2])?;
    let updated = SkillBundle::from_folder("Clip", &folder)?;
    assert!(ws
        .install_skill(&updated, here().targets, &plan.token)
        .is_err());
    assert!(ws
        .install_skill(&original, BTreeSet::new(), &plan.token)
        .is_err());
    assert_eq!(fs::read(ws.profile.path())?, before);
    let copy = ws.agent("codex")?.skills.as_ref().unwrap().join("clip");
    fs::create_dir_all(&copy)?;
    fs::write(copy.join("notes.txt"), "Mine")?;
    assert!(ws
        .install_skill(&original, here().targets, &plan.token)
        .is_err());
    assert_eq!(fs::read_to_string(copy.join("notes.txt"))?, "Mine");
    fs::remove_file(copy.join("notes.txt"))?;
    ws.install_skill(&original, here().targets, &plan.token)?;
    assert_eq!(fs::read(copy.join("clip.mp4"))?, [0, 1]);
    assert!(ws.review_install(&updated, here().targets).is_err());
    assert!(ws.document(SHARED)?.draft);
    assert!(ws.document(&skill_path(&other))?.draft);
    assert!(ws.state.ledger.link_drafts.contains_key(&other));
    assert!(!ws.agent("codex")?.output.exists());
    Ok(())
}

fn switch_skill(id: &str, enabled: bool) -> Options {
    Options {
        skill: Some(sops_core::skill_state::SkillAction::Switch {
            id: id.into(),
            enabled,
        }),
        ..Options::default()
    }
}

fn save_skill(id: &str, apps: BTreeSet<String>, expected: BTreeSet<String>) -> Options {
    Options {
        skill: Some(sops_core::skill_state::SkillAction::Save {
            id: id.into(),
            apps,
            expected,
        }),
        ..Options::default()
    }
}

#[test]
fn selecting_agents_installs_only_the_reviewed_skill_and_its_assets() -> Result<()> {
    let (_dir, mut ws) = local()?;
    let apps: BTreeSet<String> = ["codex", "claude", "pi", "antigravity"]
        .into_iter()
        .map(String::from)
        .collect();
    for name in &apps {
        let mut agent = ws.agent(name)?.clone();
        agent.enabled = true;
        agent.create_dirs = true;
        ws.set_agent(agent)?;
    }
    draft(&mut ws, SHARED, "Keep this draft")?;
    let other = ws.new_skill("Outline", "Plan work", None)?;
    ws.set_links(&other, here().targets)?;
    let id = ws.new_skill("Recap", "Meeting notes", None)?;
    draft(&mut ws, "shared/skills/recap/assets/demo.txt", "Example")?;
    let selection = save_skill(&id, apps.clone(), BTreeSet::new());
    let plan = ws.review(selection.clone())?;
    assert!(plan.can_confirm(), "{:?}", plan.blocked);
    assert_eq!(plan.changes.len(), 10);
    assert_eq!(plan.links[0].after, apps);
    assert!(plan.outputs.is_empty() && ws.link_targets(&id).is_empty());
    assert!(ws
        .confirm(
            save_skill(&id, here().targets, BTreeSet::new()),
            &plan.token
        )
        .is_err());
    ws.confirm(plan.options, &plan.token)?;
    let skill = ws.skills()?.into_iter().find(|item| item.id == id).unwrap();
    assert_eq!(skill.available_apps, apps);
    assert_eq!(skill.applied_apps, apps);
    assert!(ws.document(SHARED)?.draft && ws.document(&skill_path(&other))?.draft);
    assert_eq!(ws.link_targets(&other), here().targets);
    assert!(!ws.review(selection)?.can_confirm());
    for app in &apps {
        let agent = ws.agent(app)?;
        assert!(!agent.output.exists());
        assert_eq!(
            fs::read_to_string(agent.skills.as_ref().unwrap().join("recap/assets/demo.txt"))?,
            "Example"
        );
    }
    let fewer = ws.review(save_skill(&id, here().targets, apps))?;
    assert_eq!(fewer.changes.len(), 6);
    ws.confirm(fewer.options, &fewer.token)?;
    assert_eq!(
        ws.skills()?
            .into_iter()
            .find(|item| item.id == id)
            .unwrap()
            .available_apps,
        here().targets
    );
    Ok(())
}

#[test]
fn disabled_skill_keeps_assignments_drafts_and_assets_across_reopen_and_restore() -> Result<()> {
    let (_dir, mut ws) = local()?;
    let id = ws.new_skill("Scenes", "Draw a sunset", None)?;
    let key = skill_path(&id);
    draft(&mut ws, "shared/skills/scenes/guide.txt", "Guide")?;
    let plan = ws.review(save_skill(&id, here().targets, BTreeSet::new()))?;
    ws.confirm(plan.options, &plan.token)?;
    let shared = ws.state.setup.root.join(&key);
    let copy = ws
        .agent("codex")?
        .skills
        .as_ref()
        .unwrap()
        .join("scenes/SKILL.md");
    let original = fs::read(&shared)?;
    draft(&mut ws, &key, "Changed description")?;
    let pause = ws.review(switch_skill(&id, false))?;
    assert!(pause.can_confirm(), "{:?}", pause.blocked);
    ws.confirm(pause.options, &pause.token)?;
    let profile = ws.profile.clone();
    drop(ws);
    let mut ws = profile.open()?;
    for file in [&copy, &shared] {
        assert!(!file.exists());
        assert_eq!(
            fs::read(file.with_file_name("SKILL.md.disabled"))?,
            original
        );
        assert_eq!(
            fs::read_to_string(file.with_file_name("guide.txt"))?,
            "Guide"
        );
    }
    let skills = ws.skills()?;
    assert!(skills[0].disabled && skills[0].shared && skills[0].edited);
    assert!(skills[0].available_apps.is_empty());
    assert_eq!(skills[0].applied_apps, here().targets);
    assert_eq!(skills[0].files.len(), 2);
    assert!(ws
        .search(
            "description",
            &SearchFilter {
                agent: Some("codex".into()),
                ..Default::default()
            }
        )?
        .is_empty());
    assert_eq!(ws.document(&key)?.text, "Changed description");
    let update = ws.review(here())?;
    assert!(update.can_confirm(), "{:?}", update.blocked);
    ws.confirm(update.options, &update.token)?;
    assert!(!copy.exists() && !shared.exists());
    let resume = ws.review(switch_skill(&id, true))?;
    let receipt = ws.confirm(resume.options, &resume.token)?;
    assert_eq!(ws.skills()?[0].available_apps, here().targets);
    assert_eq!(fs::read_to_string(&copy)?, "Changed description");
    let restore = ws.review(Options {
        action: Action::Restore,
        receipt: Some(receipt.id),
        ..Default::default()
    })?;
    ws.confirm(restore.options, &restore.token)?;
    assert!(ws.skills()?[0].disabled && !copy.exists() && !shared.exists());
    let resume = ws.review(switch_skill(&id, true))?;
    ws.confirm(resume.options, &resume.token)?;
    assert_eq!(ws.skills()?[0].available_apps, here().targets);
    Ok(())
}

#[test]
fn switch_never_clobbers_an_external_copy_or_a_conflicting_entry() -> Result<()> {
    let (_dir, mut ws) = local()?;
    let id = ws.new_skill("Pages", "Page notes", None)?;
    let install = ws.review(save_skill(&id, here().targets, BTreeSet::new()))?;
    ws.confirm(install.options, &install.token)?;
    let source = ws.state.setup.root.join(skill_path(&id));
    let copy = ws
        .agent("codex")?
        .skills
        .as_ref()
        .unwrap()
        .join("pages/SKILL.md");
    let pause = ws.review(switch_skill(&id, false))?;
    let collision = source.with_file_name("SKILL.md.disabled");
    fs::write(&collision, "Private")?;
    assert!(ws.confirm(pause.options, &pause.token).is_err());
    assert_eq!(fs::read_to_string(&collision)?, "Private");
    fs::remove_file(collision)?;
    fs::write(&copy, "Other")?;
    assert!(!ws.review(switch_skill(&id, false))?.can_confirm());
    assert_eq!(fs::read_to_string(&copy)?, "Other");
    assert!(source.exists());
    Ok(())
}
