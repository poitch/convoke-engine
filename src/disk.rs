//! Reading files that are there. A machine may not be able to just then, as when too many are open, and
//! what comes of taking such a file for empty or missing would stay long after that is over.
use std::fmt::Display;
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Does this, and if it fails tries again for some three seconds. What is not there is not waited for.
pub fn patiently<T>(mut f: impl FnMut() -> Result<T>) -> Result<T> {
    for i in 0..TRIES - 1 {
        match f() {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(NAP * 2u32.pow(i)),
            r => return r,
        }
    }
    f()
}
/// How often it tries, and how long it waits after the first time. That doubles each time.
const TRIES: u32 = 7;
const NAP: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 50 });
/// What a thread goes down with if it needs a file that cannot be read.
pub struct Unread(pub String);

/// What is in a file, or None if there is no such file.
pub fn read(path: &Path) -> Result<Option<String>> {
    match patiently(|| std::fs::read(path)) {
        // What is no text is replaced, as `javac` does it.
        Ok(b) => Ok(Some(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
/// The same for whoever cannot go on without it.
pub fn text(path: &Path) -> Option<String> {
    read(path).unwrap_or_else(|e| down(path, &e))
}
/// What is in a file of which the engine knows since it started. One that is gone may be back soon.
pub fn there(path: &Path) -> String {
    text(path).unwrap_or_else(|| down(path, &"it was there when the engine started, and is not any more"))
}
/// What is in a directory, in order.
pub fn all(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut all = patiently(|| std::fs::read_dir(dir)?.map(|f| Ok(f?.path())).collect::<Result<Vec<_>>>())?;
    all.sort();
    Ok(all)
}
/// The same for whoever cannot go on without it. Nothing if there is no such directory.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    all(dir).unwrap_or_else(|e| if e.kind() == ErrorKind::NotFound { vec![] } else { down(dir, &e) })
}
/// Whether this is a directory, for whoever cannot go on without knowing. What is not there is none.
pub fn is_dir(path: &Path) -> bool {
    match patiently(|| std::fs::metadata(path)) {
        Ok(m) => m.is_dir(),
        Err(e) => e.kind() != ErrorKind::NotFound && down(path, &e),
    }
}
/// The thread goes down as in a panic, so that nothing is kept of what was being made of this file and
/// all of it is made again by whoever wants it next.
pub fn down(path: &Path, why: &dyn Display) -> ! {
    let why = format!("{}: {why}", path.display());
    eprintln!("[engine] {why}");
    std::panic::resume_unwind(Box::new(Unread(why)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_read_just_now_is_read_later() {
        // Fails so often, and says how often it was tried.
        let after = |kind: ErrorKind, fails: u32| {
            let mut n = 0;
            let r = patiently(|| {
                n += 1;
                if n > fails { Ok(()) } else { Err(kind.into()) }
            });
            (r.is_ok(), n)
        };
        assert_eq!([0, 1, TRIES - 1, TRIES].map(|n| after(ErrorKind::Other, n)), [(true, 1), (true, 2), (true, TRIES), (false, TRIES)]);
        assert_eq!(after(ErrorKind::NotFound, 1), (false, 1));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_taken_for_one_that_is_not_there() {
        let dir = std::env::temp_dir().join(format!("disk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("file");
        assert_eq!((text(&file), list(&file), is_dir(&file)), (None, vec![], false));
        std::fs::write(&file, b"caf\xe9").unwrap();
        assert_eq!((text(&file).as_deref(), list(&dir)), (Some("caf\u{fffd}"), vec![file.clone()]));
        assert!(is_dir(&dir) && !is_dir(&file));
        // Neither of them is of the kind that is asked for, and nobody can tell what is in a file.
        let asks: [&(dyn Fn() + std::panic::RefUnwindSafe); 3] = [&|| drop(text(&dir)), &|| drop(list(&file)), &|| assert!(!is_dir(&file.join("x")))];
        for ask in asks {
            assert!(std::panic::catch_unwind(ask).unwrap_err().is::<Unread>());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
