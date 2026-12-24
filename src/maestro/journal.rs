//! Adapted from NEE files.rs and compat/python/maestro_journal.py at f1b786ca,
//! Apache-2.0. One writer and one sealed snapshot per approved local job.
use super::*;
use crate::files::{create, create_dir, directory, exists};
use std::{
    fs::{self, File},
    path::PathBuf,
};
const LIMIT: u64 = 65536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    state: Snapshot,
    sha256: String,
}

pub(super) struct Journal {
    _writer: File,
    dir: PathBuf,
    path: PathBuf,
    last: Option<String>,
}

impl Journal {
    pub(super) fn open(core: &Core, plan: &Plan, resume: bool) -> Result<Self> {
        let current = Core::open(&core.root)?;
        require(
            core.project_id == current.project_id && core.config() == current.config(),
            Error::Conflict,
        )?;
        let mut dir = core.root.clone();
        for component in [".nisaba", "maestro"] {
            dir.push(component);
            if exists(&dir)? {
                directory(&dir)?
            } else {
                require(!resume, Error::Conflict)?;
                create_dir(&dir)?;
            }
        }
        // Project-wide ownership also serializes overlapping paths across jobs.
        let lock = dir.join("writer.lock");
        if !exists(&lock)? {
            require(!resume, Error::Conflict)?;
            create(&lock, &[])?;
        }
        let writer = crate::files::open_regular(&lock, 0)?;
        writer.try_lock().map_err(|_| Error::Conflict)?;
        let path = dir.join(format!("{}.json", plan.job_id));
        require(exists(&path)? == resume, Error::Conflict)?;
        Ok(Self {
            _writer: writer,
            dir,
            path,
            last: None,
        })
    }
    pub(super) fn load(&mut self, plan: &Plan) -> Result<Snapshot> {
        let bytes = crate::files::read(&self.path, LIMIT)?;
        let saved: Sealed = serde_json::from_slice(&bytes)?;
        require(
            saved.sha256 == digest(&saved.state)? && bytes == serde_json::to_vec(&saved)?,
            Error::Conflict,
        )?;
        saved.state.validate(plan)?;
        self.last = Some(hash(&bytes));
        Ok(saved.state)
    }
    pub(super) fn save(&mut self, state: &Snapshot) -> Result<()> {
        directory(&self.dir)?;
        if let Some(last) = &self.last {
            require(
                &hash(&crate::files::read(&self.path, LIMIT)?) == last,
                Error::Conflict,
            )?;
        } else {
            require(!exists(&self.path)?, Error::Conflict)?
        }
        let bytes = serde_json::to_vec(&Sealed {
            state: state.clone(),
            sha256: digest(state)?,
        })?;
        require(bytes.len() as u64 <= LIMIT, Error::Limit)?;
        let tmp = self.dir.join(format!(
            ".{}-{}-{}.tmp",
            std::process::id(),
            now_ms()?,
            state.seq
        ));
        create(&tmp, &bytes)?;
        fs::rename(&tmp, &self.path)?;
        #[cfg(unix)]
        File::open(&self.dir)?.sync_all()?;
        self.last = Some(hash(&bytes));
        Ok(())
    }
}
