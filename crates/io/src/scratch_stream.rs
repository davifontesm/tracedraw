//! A private disk-backed stream for the native 64-bit Linux reader.
use bytes::Bytes;
use memmap2::Mmap;
use rustix::fs::{fstatvfs, open, Mode, OFlags};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Store a stream on the user's cache filesystem. The kernel deletes the
/// unnamed file once the last mapping or handle is dropped, even on exit.
pub fn store(
    expected: u64,
    fill: &mut dyn FnMut(&mut dyn Write) -> io::Result<()>,
) -> io::Result<Bytes> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")))
        .ok_or_else(|| io::Error::other("no cache directory for the drawing streams"))?;
    std::fs::create_dir_all(&cache)?;
    store_in(&cache, expected, fill)
}

fn store_in(
    dir: &Path,
    expected: u64,
    fill: &mut dyn FnMut(&mut dyn Write) -> io::Result<()>,
) -> io::Result<Bytes> {
    let fd = open(
        dir,
        OFlags::TMPFILE | OFlags::EXCL | OFlags::RDWR | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?;
    let mut file = File::from(fd);
    // A tmpfs would charge the drawing back to RAM, defeating the spill.
    // Filesystem IDs from linux/magic.h (tmpfs and ramfs).
    if matches!(
        rustix::fs::fstatfs(&file)?.f_type as u32,
        0x0102_1994 | 0x8584_58f6
    ) {
        return Err(io::Error::other(
            "the drawing cache is on a memory filesystem",
        ));
    }
    let fs = fstatvfs(&file)?;
    let available = fs.f_bavail.saturating_mul(fs.f_frsize);
    if expected > available {
        return Err(io::Error::new(
            io::ErrorKind::StorageFull,
            "not enough disk space for drawing streams",
        ));
    }
    fill(&mut file)?;
    // Surface delayed write errors before lending any bytes to the parser.
    // Clean writes stay in the page cache for the parser and can be reclaimed
    // by the kernel when memory is needed.
    file.sync_data()?;
    if file.metadata()?.len() == 0 {
        return Ok(Bytes::new());
    }
    // SAFETY: O_TMPFILE | O_EXCL creates an unnamed inode that cannot be
    // linked. The callback can only write, never obtain or duplicate the
    // descriptor. All writes end before mapping; this sole descriptor
    // is then dropped and the mapping is read-only for its lifetime.
    let map = unsafe { Mmap::map(&file)? };
    let _ = map.advise(memmap2::Advice::Sequential);
    Ok(Bytes::from_owner(map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unnamed_scratch_stream_lives_as_long_as_its_bytes() {
        let cache = std::env::current_dir().unwrap();
        // The standard test checkout on Linux supports anonymous disk files.
        // On a memory-only or unsupported filesystem the adapter reports it.
        let map = match store_in(&cache, 6, &mut |w| w.write_all(b"abcdef")) {
            Ok(map) => map,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::ReadOnlyFilesystem
                ) || e.to_string().contains("memory filesystem") =>
            {
                return
            }
            Err(e) => panic!("scratch stream: {e}"),
        };
        let range = map.slice(2..5);
        drop(map);
        assert_eq!(&range[..], b"cde");
        let error = store_in(&cache, 6, &mut |w| {
            w.write_all(b"abc")?;
            Err(io::Error::other("cancelled"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "cancelled");
    }
}
