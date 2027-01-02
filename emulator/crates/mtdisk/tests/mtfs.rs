//! The `mtfs` tool's `put`: where a file lands, as `cp` decides.

use std::path::Path;
use std::process::Command;

fn mtfs(dir: &Path, args: &[&str]) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_mtfs"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.status.success(), "mtfs {args:?}: {text}");
    text
}

#[test]
fn put_places_a_file_as_cp_does() {
    let dir = std::env::temp_dir().join(format!("mtfs-put-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), b"some notes\r\n").unwrap();
    mtfs(&dir, &["format", "d.img", "1M"]);
    // No PATH: the root, under the file's name.
    let out = mtfs(&dir, &["put", "d.img", "notes.txt"]);
    assert_eq!(out, "d.img: /notes.txt, 12 bytes\n");
    // A PATH ending in '/': into that directory (made if need be).
    assert!(mtfs(&dir, &["put", "d.img", "notes.txt", "/code/"]).contains("/code/notes.txt"));
    // A directory that is there: into it, with -x anywhere after FILE.
    mtfs(&dir, &["mkdir", "d.img", "/bin"]);
    assert!(mtfs(&dir, &["put", "d.img", "notes.txt", "-x", "/bin"]).contains("/bin/notes.txt"));
    // Anything else: the new file's own path.
    assert!(mtfs(&dir, &["put", "d.img", "notes.txt", "/code/other"]).contains("/code/other,"));
    let bytes = std::fs::read(dir.join("d.img")).unwrap();
    let d = mtdisk::elfs::Disk::new(&bytes).unwrap();
    assert!(d.lookup("/code").unwrap().is_dir());
    for f in [
        "/notes.txt",
        "/code/notes.txt",
        "/bin/notes.txt",
        "/code/other",
    ] {
        let e = d.lookup(f).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!(d.read(&e).unwrap(), b"some notes\r\n", "{f}");
    }
    assert!(d.lookup("/bin/notes.txt").unwrap().flags & mtdisk::elfs::FF_EXEC != 0);
    assert!(d.check().is_empty(), "{:?}", d.check());
    let _ = std::fs::remove_dir_all(&dir);
}
