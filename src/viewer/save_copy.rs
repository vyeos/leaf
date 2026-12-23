//! Save a copy: a whole new file or none, and never the open file itself.

use super::{PdfViewer, document::DialogParent};
use gpui::*;
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::Path,
};

impl PdfViewer {
    pub(crate) fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let source = doc.path.clone();
        // Async for the same reason as `open_dialog`.
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .set_file_name(doc.file_name())
            .set_parent(&DialogParent(window));
        if let Some(dir) = source.parent() {
            dialog = dialog.set_directory(dir);
        }
        let picked = dialog.save_file();
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = picked.await else {
                return;
            };
            let target = file.path().to_path_buf();
            let to = target.clone();
            let result = cx.background_executor().spawn(async move { copy_whole(&source, &to) }).await;
            this.update(cx, |this, cx| match result {
                Ok(true) => this.show_osd(format!("Saved a copy to {}", target.display()), cx),
                Ok(false) => this.show_osd("That is the open file itself. Pick another name or folder.", cx),
                Err(err) => {
                    let name = target.file_name().unwrap_or_default().to_string_lossy();
                    this.show_error(format!("Could not save {name}: {err}"), cx)
                }
            })
            .ok();
        })
        .detach();
    }
}

/// Copies `source` to `target`, or does nothing and returns false if they are
/// one file: another path, a link or another spelling can lead to it too, and
/// copying a file over itself empties it. What is at `target` is only replaced
/// once all of the copy is written beside it.
fn copy_whole(source: &Path, target: &Path) -> io::Result<bool> {
    if target.exists() && same_file::is_same_file(source, target)? {
        return Ok(false);
    }
    // Through a link, replace the file it leads to rather than the link.
    let target = target.canonicalize().unwrap_or_else(|_| target.to_path_buf());
    let mut name = target.file_name().ok_or(io::ErrorKind::InvalidInput)?.to_os_string();
    name.push(format!(".{}.part", std::process::id()));
    let part = target.with_file_name(name);
    let copied = write_part(source, &part).and_then(|()| {
        if let Ok(old) = fs::metadata(&target) {
            _ = fs::set_permissions(&part, old.permissions());
        }
        fs::rename(&part, &target)
    });
    if copied.is_err() {
        _ = fs::remove_file(&part);
    }
    copied.map(|()| true)
}

/// Writes all of `source` to the new file `part`, onto the disk.
fn write_part(source: &Path, part: &Path) -> io::Result<()> {
    let mut from = File::open(source)?;
    let mut to = OpenOptions::new().write(true).create_new(true).open(part)?;
    let expected = from.metadata()?.len();
    io::copy(&mut from, &mut to)?;
    to.sync_all()?;
    if to.metadata()?.len() != expected {
        return Err(io::Error::other("the file changed while it was copied"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::copy_whole;
    use std::{fs, path::PathBuf};

    /// A folder of its own, gone with the test.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("leaf-copy-{name}-{}", std::process::id()));
            _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn files(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn copies_and_replaces() {
        let dir = Dir::new("replaces");
        let (a, b) = (dir.0.join("a.pdf"), dir.0.join("b.pdf"));
        fs::write(&a, "the document").unwrap();
        assert!(copy_whole(&a, &b).unwrap());
        fs::write(&b, "something older, and longer").unwrap();
        assert!(copy_whole(&a, &b).unwrap());
        assert_eq!(fs::read_to_string(&b).unwrap(), "the document");
        assert_eq!(dir.files(), 2);
    }

    #[test]
    fn never_touches_the_file_itself() {
        let dir = Dir::new("itself");
        let a = dir.0.join("a.pdf");
        fs::write(&a, "the document").unwrap();
        // The same file by other paths: through its folder, and by a hard link.
        let roundabout = dir.0.join("..").join(dir.0.file_name().unwrap()).join("a.pdf");
        let link = dir.0.join("link.pdf");
        fs::hard_link(&a, &link).unwrap();
        for target in [&a, &roundabout, &link] {
            assert!(!copy_whole(&a, target).unwrap());
            assert_eq!(fs::read_to_string(&a).unwrap(), "the document");
        }
    }

    #[cfg(unix)]
    #[test]
    fn sees_through_symbolic_links() {
        let dir = Dir::new("symlinks");
        let real = dir.0.join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("a.pdf"), "the document").unwrap();
        fs::write(real.join("b.pdf"), "another").unwrap();
        std::os::unix::fs::symlink(&real, dir.0.join("folder")).unwrap();
        std::os::unix::fs::symlink(real.join("b.pdf"), dir.0.join("b.pdf")).unwrap();

        assert!(!copy_whole(&real.join("a.pdf"), &dir.0.join("folder/a.pdf")).unwrap());
        assert_eq!(fs::read_to_string(real.join("a.pdf")).unwrap(), "the document");
        // The link stays one, and what it leads to is replaced.
        assert!(copy_whole(&real.join("a.pdf"), &dir.0.join("b.pdf")).unwrap());
        assert!(dir.0.join("b.pdf").is_symlink());
        assert_eq!(fs::read_to_string(real.join("b.pdf")).unwrap(), "the document");
    }

    #[test]
    fn a_failed_copy_leaves_what_was_there() {
        let dir = Dir::new("fails");
        let old = dir.0.join("old.pdf");
        fs::write(&old, "what was there").unwrap();
        assert!(copy_whole(&dir.0.join("gone.pdf"), &old).is_err());
        assert_eq!(fs::read_to_string(&old).unwrap(), "what was there");
        assert_eq!(dir.files(), 1);
        // A folder in the way, or none to write to.
        let folder = dir.0.join("folder.pdf");
        fs::create_dir(&folder).unwrap();
        assert!(copy_whole(&old, &folder).is_err());
        assert!(copy_whole(&old, &dir.0.join("no such folder").join("a.pdf")).is_err());
        assert_eq!(dir.files(), 2);
    }
}
