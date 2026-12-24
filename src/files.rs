// Adapted for Nisaba v2 from NEE files.rs at f1b786ca (Apache-2.0).
//! Trusted local directories only. Never follow input links or traverse parents.
use crate::{Error, Result, require};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    path::{Component, Path},
};

pub(crate) fn plain(meta: &Metadata) -> Result<()> {
    require(!meta.is_symlink(), Error::Denied)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        require(meta.file_attributes() & 0x400 == 0, Error::Denied)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        require(!meta.is_file() || meta.nlink() == 1, Error::Denied)?;
    }
    Ok(())
}
pub fn directory(path: &Path) -> Result<()> {
    require(
        path.is_absolute()
            && path.parent().is_some()
            && !path.to_string_lossy().starts_with("//")
            && !path.to_string_lossy().starts_with(r"\\"),
        Error::Denied,
    )?;
    require(
        path.to_str().is_some_and(|s| s.len() <= 4096),
        Error::Denied,
    )?;
    for component in path.components() {
        #[cfg(windows)]
        if let Component::Prefix(prefix) = component {
            require(
                matches!(prefix.kind(), std::path::Prefix::Disk(_)),
                Error::Denied,
            )?;
        }
        require(component != Component::ParentDir, Error::Denied)?;
        #[cfg(windows)]
        if let Component::Normal(part) = component {
            let name = part.to_string_lossy();
            require(
                !name.ends_with([' ', '.']) && !name.contains(':') && !crate::device_name(&name),
                Error::Denied,
            )?;
        }
    }
    for parent in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let info = parent.symlink_metadata()?;
        plain(&info)?;
        require(info.is_dir(), Error::Denied)?;
    }
    Ok(())
}

pub(crate) fn open_regular(path: &Path, limit: u64) -> Result<File> {
    let info = path.symlink_metadata()?;
    plain(&info)?;
    require(info.is_file(), Error::Denied)?;
    require(info.len() <= limit, Error::Limit)?;
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT prevents a final-component reparse on open.
        options.custom_flags(0x0020_0000);
    }
    let input = options.open(path)?;
    let opened = input.metadata()?;
    plain(&opened)?;
    require(opened.is_file(), Error::Denied)?;
    #[cfg(windows)]
    require(
        winapi_util::file::information(&input)?.number_of_links() == 1,
        Error::Denied,
    )?;

    Ok(input)
}

pub fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let input = open_regular(path, limit)?;
    let mut bytes = Vec::new();
    input.take(limit + 1).read_to_end(&mut bytes)?;
    require(bytes.len() as u64 <= limit, Error::Limit)?;
    Ok(bytes)
}
pub fn optional(path: &Path) -> Result<Vec<u8>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        _ => read(path, 4096),
    }
}

pub(crate) fn create_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(path)?;
    directory(path)
}

pub(crate) fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

pub(crate) fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
