use crate::args::Scope;
use crate::{approve, interactive, read_prompt, terminal_text, Approval, Output};
use anyhow::{ensure, Context, Result};
use serde_json::json;
use sops_core::{
    documents::Edit,
    profile::{Profile, Workspace, SHARED},
};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::Command,
};

const TEXT_LIMIT: u64 = 2 * 1024 * 1024;

fn source(workspace: &Workspace, scope: &Scope) -> Result<String> {
    let host = &workspace.state.setup.host;
    match (&scope.agent, scope.here) {
        (Some(agent), here) => {
            workspace.agent(agent)?;
            if here {
                Ok(format!("hosts/{host}/{agent}.md"))
            } else {
                Ok(format!("agents/{agent}/extra.md"))
            }
        }
        (None, true) => Ok(format!("hosts/{host}/host.md")),
        (None, false) => Ok(SHARED.into()),
    }
}

fn read_text(input: impl Read) -> Result<String> {
    let mut text = String::new();
    input.take(TEXT_LIMIT + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= TEXT_LIMIT,
        "Use a text file under 2 MB."
    );
    Ok(text)
}

fn edit_with_program(text: &str) -> Result<String> {
    let editor = env::var("VISUAL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| env::var("EDITOR").ok())
        .context("Set VISUAL or EDITOR, or use --stdin.")?;
    let args = if Path::new(&editor).is_file() {
        vec![editor]
    } else {
        shlex::split(&editor).context("The editor command has unmatched quotes.")?
    };
    let (program, args) = args
        .split_first()
        .context("Set VISUAL or EDITOR, or use --stdin.")?;
    let mut directory = tempfile::Builder::new();
    directory.prefix("sops-edit-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        directory.permissions(fs::Permissions::from_mode(0o700));
    }
    let private = directory.tempdir()?;
    let mut file = tempfile::Builder::new()
        .suffix(".md")
        .tempfile_in(private.path())?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    let status = Command::new(program)
        .args(args)
        .arg(file.path())
        .status()
        .context("Could not open the selected editor.")?;
    ensure!(status.success(), "The editor did not finish successfully.");
    let metadata = fs::symlink_metadata(file.path())?;
    ensure!(metadata.is_file(), "The editor must save a regular file.");
    read_text(fs::File::open(file.path())?)
}

fn quick_notes_end(text: &str) -> Option<usize> {
    let mut offset = 0;
    let mut level = None;
    let mut fence: Option<(char, usize)> = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start_matches(' ');
        if line.len() - trimmed.len() < 4 {
            let marker = trimmed.chars().next().unwrap_or_default();
            let count = trimmed.chars().take_while(|&ch| ch == marker).count();
            if let Some((opening, length)) = fence {
                if opening == marker && count >= length && trimmed[count..].trim().is_empty() {
                    fence = None;
                }
            } else if matches!(marker, '`' | '~') && count >= 3 {
                fence = Some((marker, count));
            } else if marker == '#' && count <= 6 && trimmed[count..].starts_with(' ') {
                if level.is_some_and(|level| count <= level) {
                    return Some(offset);
                }
                if level.is_none()
                    && trimmed[count..].trim().trim_end_matches('#').trim() == "Quick notes"
                {
                    level = Some(count);
                }
            }
        }
        offset += line.len();
    }
    level.map(|_| text.len())
}

fn append_note(text: &str, note: &str, shared: bool) -> String {
    let note = note.trim();
    let note = note.lines().collect::<Vec<_>>().join("\n  ");
    let position = if shared {
        quick_notes_end(text)
    } else {
        Some(text.len())
    };
    if let Some(position) = position {
        let (before, after) = text.split_at(position);
        let newline = if before.is_empty() || before.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let gap = if after.is_empty() { "" } else { "\n" };
        format!("{before}{newline}- {note}\n{gap}{after}")
    } else {
        let gap = if text.is_empty() || text.ends_with("\n\n") {
            ""
        } else if text.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        format!("{text}{gap}## Quick notes\n\n- {note}\n")
    }
}

pub fn edit(
    profile: &Profile,
    scope: Scope,
    stdin: bool,
    append: bool,
    approval: &Approval,
    output: &Output,
) -> Result<()> {
    let workspace = profile.inspect_state()?;
    workspace.writable()?;
    let id = source(&workspace, &scope)?;
    let document = workspace.document(&id)?;
    if approval.confirm.is_none() {
        let mut info = json!({
            "source": id, "destination": workspace.state.setup.root,
            "version": document.version, "draft": document.draft, "conflict": document.conflict,
        });
        if output.show_text {
            info["text"] = json!(document.text);
        }
        output.print(info, || {
            println!(
                "Private draft for {} in {}",
                terminal_text(&id),
                terminal_text(&workspace.state.setup.root.to_string_lossy())
            );
            println!("Version: {}", document.version);
            if output.show_text {
                println!("{}", terminal_text(&document.text));
            }
        })?;
    }
    if approval.dry_run {
        return Ok(());
    }
    ensure!(
        !document.conflict,
        "Compare the private draft with the changed source in SOPs."
    );
    ensure!(
        stdin || (interactive() && !output.json),
        "Use --stdin with --confirm in automation."
    );
    ensure!(
        approval.confirm.is_some() || (interactive() && !output.json),
        "Use --dry-run to get the draft version, then pass it with --confirm."
    );
    if let Some(confirm) = &approval.confirm {
        ensure!(
            confirm == &document.version,
            "The draft version changed. Review it again."
        );
    }
    let input = if stdin {
        read_text(io::stdin().lock())?
    } else if append {
        read_prompt("Note: ")?
    } else {
        edit_with_program(&document.text)?
    };
    let text = if append {
        ensure!(!input.trim().is_empty(), "Enter a note.");
        append_note(&document.text, &input, id == SHARED)
    } else {
        input
    };
    if approve(
        approval,
        &document.version,
        "Save this private draft?",
        output,
    )? {
        let mut workspace = profile.open()?;
        workspace.writable()?;
        ensure!(
            source(&workspace, &scope)? == id,
            "The draft destination changed. Review it again."
        );
        let documents = workspace.edit(&[Edit {
            id,
            text: Some(text),
            version: document.version,
            resolve: false,
        }])?;
        let saved = &documents[0];
        output.print(
            json!({"source": saved.id, "version": saved.version, "draft": saved.draft}),
            || {
                println!("Private draft saved.");
            },
        )?;
    }
    Ok(())
}
