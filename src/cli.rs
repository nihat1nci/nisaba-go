use crate::{Core, Error, Request, Result, VERSION, mcp};
use serde_json::json;
use std::{
    env,
    io::{self, Read, Write},
    path::PathBuf,
};

fn dispatch(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<()> {
    let mut workspace = None;
    let mut command = None;
    let mut stdio = false;
    let mut direct = false;
    let mut compact = false;
    let mut context = false;
    let mut repo = false;
    let mut git = None;
    let mut checkpoint = false;
    let mut one_wave = false;
    let mut host = None;
    let mut grants = Vec::new();
    let mut approval = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--workspace") if workspace.is_none() => {
                workspace = Some(PathBuf::from(args.next().ok_or(Error::Invalid)?))
            }
            Some("--memory-host") if host.is_none() => {
                host = Some(
                    args.next()
                        .and_then(|v| v.into_string().ok())
                        .ok_or(Error::Invalid)?,
                )
            }
            Some("--allow-skill") if grants.len() < 2 => {
                grants.push(
                    args.next()
                        .and_then(|v| v.into_string().ok())
                        .ok_or(Error::Invalid)?,
                );
            }
            Some("--approve") if approval.is_none() => {
                approval = Some(
                    args.next()
                        .and_then(|v| v.into_string().ok())
                        .ok_or(Error::Invalid)?,
                )
            }
            Some("--stdio") if !stdio => stdio = true,
            Some("--direct") if !direct => direct = true,
            Some("--compact") if !compact => compact = true,
            Some("--context") if !context => context = true,
            Some("--repo") if !repo => repo = true,
            Some("--repo-git") if git.is_none() => {
                git = Some(PathBuf::from(args.next().ok_or(Error::Invalid)?))
            }
            Some("--checkpoint") if !checkpoint => checkpoint = true,
            Some("--one-wave") if !one_wave => one_wave = true,
            Some(_) if command.is_none() => command = Some(arg),
            _ => return Err(Error::Invalid),
        }
    }
    let cmd = command
        .as_deref()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or(Error::Invalid)?;
    if (approval.is_some() && !matches!(cmd, "memory" | "skills"))
        || (!grants.is_empty() && !matches!(cmd, "skills" | "mcp" | "context"))
        || (host.is_some() && !matches!(cmd, "memory" | "mcp" | "doctor" | "skills" | "context"))
        || ((stdio || direct || compact || context || repo) && cmd != "mcp")
        || (git.is_some() && !repo && cmd != "repo")
        || (checkpoint && cmd != "simulate")
        || (one_wave && !checkpoint)
    {
        return Err(Error::Invalid);
    }
    if matches!(cmd, "version" | "--version" | "-V") {
        if workspace.is_some() {
            return Err(Error::Invalid);
        }
        writeln!(io::stdout(), "nisaba {VERSION}")?;
        return Ok(());
    }
    let root = match workspace {
        Some(p) => p,
        None => env::current_dir()?,
    };
    let mut core = Core::open(&root)?;
    if let Some(label) = host {
        core = core.with_memory(label)?;
    }
    for grant in grants {
        core = core.with_skill(&grant)?;
    }
    core.mcp_direct = direct;
    core.mcp_compact = compact;
    if context {
        core = core.with_context();
    }
    if repo || matches!(cmd, "repo" | "discover") {
        core = core.with_repo(git)?;
    }
    let mut input = Vec::new();
    let op = match cmd {
        "mcp" => return mcp::serve(&core, io::stdin().lock(), io::stdout()),
        "doctor" => Request::Doctor,
        "readiness" => Request::Readiness,
        "repo" | "discover" | "context" | "skills" | "memory" | "inventory" | "plan"
        | "simulate" | "resume" => {
            let bound = u64::from(core.config().execution.max_frame_bytes);
            io::stdin().lock().take(bound + 1).read_to_end(&mut input)?;
            use crate::maestro::Mode;
            match cmd {
                "repo" | "discover" | "context" | "memory" | "skills" => {
                    let reply = if cmd == "repo" {
                        core.repository(&input, &core.budget())?
                    } else if cmd == "discover" {
                        core.discover(&input, &core.budget())?
                    } else if cmd == "context" {
                        core.context(&input, &core.budget())?
                    } else if cmd == "skills" {
                        core.skills(&input, approval.as_deref(), &core.budget())?
                    } else {
                        core.memory(&input, approval.as_deref(), &core.budget())?
                    };
                    writeln!(io::stdout(), "{reply}")?;
                    return Ok(());
                }
                "inventory" => Request::Inventory(&input),
                "plan" => Request::Plan(core.decode_task(&input)?),
                _ => {
                    let mode = if cmd == "resume" {
                        Mode::Resume
                    } else if one_wave {
                        Mode::OneWave
                    } else if checkpoint {
                        Mode::Checkpoint
                    } else {
                        Mode::Ephemeral
                    };
                    Request::Simulate(core.decode_task(&input)?, mode)
                }
            }
        }
        "evaluate" => Request::Evaluate,
        _ => return Err(Error::Invalid),
    };
    let report = core.execute(op, &core.budget())?;
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &report)?;
    writeln!(out)?;
    Ok(())
}

/// Share argument validation, stdio, cancellation and error serialization across front ends.
pub fn run(arguments: impl IntoIterator<Item = std::ffi::OsString>) -> u8 {
    match dispatch(arguments.into_iter()) {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{}", json!({"schema":1,"error":error}));
            2
        }
    }
}
