//! Native derived-output publication (#4910). CLI/FFI writers adopt this in #4698;
//! originals and sidecars are never destinations.
use std::io::{self, Write};
use std::path::Path;

#[cfg(windows)]
fn file_identity(path: &Path) -> io::Result<(u32, u64)> {
    use std::fs::File;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let file = File::open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((
        info.dwVolumeSerialNumber,
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    ))
}

fn protected(path: &Path) -> bool {
    // Lossy conversion only affects the basename; ASCII dots and suffixes survive.
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    #[cfg(windows)]
    let name = name.trim_end_matches(['.', ' ']);
    let ext = name.rsplit_once('.').map_or("", |pair| pair.1);
    ext.eq_ignore_ascii_case("xmp")
        || rawler::decoders::supported_extensions()
            .iter()
            .any(|raw| ext.eq_ignore_ascii_case(raw))
}

/// Reject output aliases of the image or any explicitly supplied sidecar.
pub fn validate_destination(out: &Path, inputs: &[&Path]) -> io::Result<()> {
    let deny = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "output would replace an original or sidecar",
        )
    };
    if protected(out) {
        return Err(deny());
    }
    let resolved = match out.canonicalize() {
        Ok(path) => path,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if protected(&resolved) {
        return Err(deny());
    }
    for input in inputs {
        let source = match input.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if resolved == source {
            return Err(deny());
        }
        // Canonicalization misses hard links; reject source aliases too.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let source = source.metadata()?;
            let destination = resolved.metadata()?;
            if source.dev() == destination.dev() && source.ino() == destination.ino() {
                return Err(deny());
            }
        }
        #[cfg(windows)]
        if file_identity(&resolved)? == file_identity(&source)? {
            return Err(deny());
        }
    }
    Ok(())
}

/// Atomically replace the destination from a random same-directory temp file.
/// The containing directory must be trusted.
pub fn write_derived(out: &Path, inputs: &[&Path], bytes: &[u8]) -> io::Result<()> {
    // Retry Windows rename contention with fresh staging and alias checks.
    #[cfg(windows)]
    for attempt in 0..20 {
        match write_derived_once(out, inputs, bytes) {
            Err(error) if attempt < 19 && matches!(error.raw_os_error(), Some(5 | 32)) => {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            result => return result,
        }
    }
    #[cfg(windows)]
    unreachable!("the final publication attempt always returns");

    #[cfg(not(windows))]
    write_derived_once(out, inputs, bytes)
}

fn write_derived_once(out: &Path, inputs: &[&Path], bytes: &[u8]) -> io::Result<()> {
    validate_destination(out, inputs)?;
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".maple-export-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Match ordinary output creation; the kernel applies the process umask.
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut staging = builder.tempfile_in(parent)?;
    staging.write_all(bytes)?;
    sync_durably(staging.as_file())?;
    validate_destination(out, inputs)?;
    staging.persist(out).map_err(|e| e.error)?;
    // On Unix the rename is durable only after the containing directory is synced.
    #[cfg(unix)]
    sync_durably(&std::fs::File::open(parent)?)?;
    Ok(())
}

/// `File::sync_all`, except where macOS smbfs refuses the F_FULLFSYNC it issues
/// (#6478): a client cannot flush a server's drive cache, so on a network volume
/// plain fsync (SMB2 FLUSH) is the strongest flush on offer. Local media that
/// refuse a full flush still fail.
pub fn sync_durably(file: &std::fs::File) -> io::Result<()> {
    match file.sync_all() {
        #[cfg(target_vendor = "apple")]
        Err(error) if falls_back_to_fsync(&error, on_local_volume(file)) => fsync(file),
        result => result,
    }
}

#[cfg(all(unix, any(target_vendor = "apple", test)))]
fn falls_back_to_fsync(full_flush_error: &io::Error, on_local_volume: bool) -> bool {
    full_flush_error.raw_os_error() == Some(libc::ENOTSUP) && !on_local_volume
}

#[cfg(target_vendor = "apple")]
fn on_local_volume(file: &std::fs::File) -> bool {
    use std::os::fd::AsRawFd;
    let mut volume = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: the descriptor is open for `file`'s lifetime and `volume` is a
    // writable statfs-sized buffer.
    if unsafe { libc::fstatfs(file.as_raw_fd(), volume.as_mut_ptr()) } != 0 {
        return true;
    }
    // SAFETY: fstatfs returned 0, so it initialized the whole struct.
    let volume = unsafe { volume.assume_init() };
    volume.f_flags & libc::MNT_LOCAL as u32 != 0
}

#[cfg(target_vendor = "apple")]
fn fsync(file: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: the descriptor is open for `file`'s lifetime.
    if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::falls_back_to_fsync;
    use std::io;

    #[test]
    fn a_network_volume_refusing_a_full_flush_falls_back_to_fsync() {
        let refused = io::Error::from_raw_os_error(libc::ENOTSUP);
        assert!(falls_back_to_fsync(&refused, false));
    }

    #[test]
    fn a_local_volume_refusing_a_full_flush_still_fails() {
        let refused = io::Error::from_raw_os_error(libc::ENOTSUP);
        assert!(!falls_back_to_fsync(&refused, true));
    }

    #[test]
    fn an_io_error_never_falls_back() {
        let failed = io::Error::from_raw_os_error(libc::EIO);
        assert!(!falls_back_to_fsync(&failed, false));
    }
}
