use super::*;
use crate::effects::links::{link_file, link_folder};

fn workspace() -> (tempfile::TempDir, Workspace) {
    let folder = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(&folder.path().join("home")).unwrap();
    (folder, workspace)
}

#[test]
fn paths_cannot_leave_the_workspace() {
    let (folder, workspace) = workspace();
    fs::write(folder.path().join("secret.txt"), "secret").unwrap();
    link_folder(folder.path(), workspace.root().join("up")).unwrap();
    link_file(folder.path().join("new.txt"), workspace.root().join("dangling")).unwrap();

    for path in ["../secret.txt", "/etc/passwd", "a/../../secret.txt", "up/secret.txt"] {
        assert!(matches!(workspace.read(path), Err(OsError::Denied(_))), "{path}");
    }
    for path in ["../new.txt", "up/new.txt", "up/deep/new.txt", "dangling"] {
        assert!(matches!(workspace.write(path, "x"), Err(OsError::Denied(_))), "{path}");
    }
    assert!(workspace.delete("up/secret.txt").is_err());
    assert!(!folder.path().join("new.txt").exists());
    assert!(folder.path().join("secret.txt").exists());
}

#[test]
fn folders_come_first_and_the_trash_is_hidden() {
    let (_folder, workspace) = workspace();
    for path in ["beta.txt", "Alpha.txt", "zoo/lion.txt", "old.txt"] {
        workspace.write(path, "text").unwrap();
    }
    workspace.delete("old.txt").unwrap();

    let listing = workspace.list(".").unwrap();
    let names: Vec<&str> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["zoo", "Alpha.txt", "beta.txt"]);
    let alpha = &listing["entries"][1];
    assert_eq!((&alpha["is_dir"], &alpha["size"]), (&json!(false), &json!(4)));
    let changed = alpha["changed"].as_str().unwrap();
    assert_eq!(changed.len(), "2026-12-25 19:30".len(), "{changed}");
    assert!(workspace.list(".trash").is_err());
    assert!(workspace.read("./.TRASH/deleted-1-old.txt").is_err());
}

#[test]
fn a_deleted_folder_comes_back_whole() {
    let (_folder, workspace) = workspace();
    workspace.write("docs/a.txt", "a").unwrap();
    let change = workspace.delete("docs").unwrap();
    assert!(!workspace.exists("docs"));
    workspace.apply(&change, true).unwrap();
    assert_eq!(workspace.read("docs/a.txt").unwrap(), "a");
    workspace.apply(&change, false).unwrap();
    assert!(!workspace.exists("docs"));
}

#[test]
fn undo_of_a_new_file_also_removes_the_folders_that_were_made_for_it() {
    let (_folder, workspace) = workspace();
    fs::create_dir(workspace.root().join("old")).unwrap();
    let first = workspace.write("old/x/y/a.txt", "a").unwrap().unwrap();
    let second = workspace.write("old/x/b.txt", "b").unwrap().unwrap();
    workspace.apply(&first, true).unwrap();
    assert!(workspace.exists("old/x/b.txt") && !workspace.exists("old/x/y"));
    workspace.apply(&first, false).unwrap();
    workspace.apply(&second, true).unwrap();
    workspace.apply(&first, true).unwrap();
    assert!(workspace.exists("old") && !workspace.exists("old/x"));
}

#[test]
fn undo_refuses_to_destroy_newer_work() {
    let (_folder, workspace) = workspace();
    let change = workspace.write("a.txt", "one").unwrap().unwrap();
    fs::write(workspace.root().join("a.txt"), "edited elsewhere").unwrap();
    assert!(workspace.apply(&change, true).is_err());
    assert_eq!(workspace.read("a.txt").unwrap(), "edited elsewhere");
}

#[test]
fn files_that_are_not_text_are_left_alone() {
    let (_folder, workspace) = workspace();
    fs::write(workspace.root().join("photo.png"), [0x89, 0xff, 0x00]).unwrap();
    assert!(workspace.read("photo.png").is_err());
    assert!(workspace.write("photo.png", "text").is_err());
    assert_eq!(fs::read(workspace.root().join("photo.png")).unwrap(), [0x89, 0xff, 0x00]);
    assert!(workspace.delete(".").is_err());
}

#[cfg(windows)]
#[test]
fn a_path_that_means_something_else_on_windows_is_refused() {
    let (folder, workspace) = workspace();
    fs::write(folder.path().join("secret.txt"), "secret").unwrap();
    // Where the trash is when nothing can move out of the workspace. Windows calls it `TRASH~1` too.
    fs::create_dir(workspace.root().join(".trash")).unwrap();
    fs::write(workspace.root().join(".trash/deleted-1-old.txt"), "text").unwrap();
    let full = folder.path().join("secret.txt").display().to_string();
    for path in [
        &*full,
        &full.replace('\\', "/"),
        r"..\secret.txt",
        r"\\localhost\C$\Windows\win.ini",
        "C:secret.txt",
        "a.txt:hidden",
        "NUL",
        ".trash./deleted-1-old.txt",
        "TRASH~1/deleted-1-old.txt",
    ] {
        assert!(workspace.read(path).is_err(), "{path}");
        assert!(matches!(workspace.write(path, "x"), Err(OsError::Denied(_))), "{path}");
    }
    assert_eq!(fs::read_to_string(folder.path().join("secret.txt")).unwrap(), "secret");
}

#[test]
fn paths_always_have_slashes() {
    let (_folder, workspace) = workspace();
    let change = workspace.write("a/b/c.txt", "x").unwrap().unwrap();
    let ChangeKind::FileWritten { made_folder, .. } = change else { panic!("{change:?}") };
    assert_eq!(made_folder.as_deref(), Some("a"));
    assert_eq!(workspace.real("a/b/new/d.txt").as_deref(), Some("a/b/new/d.txt"));
    assert!(!workspace.root().to_string_lossy().starts_with(r"\\?\"));
}

#[test]
fn the_trash_of_an_older_salmos_moves_out_of_the_workspace() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("home");
    fs::create_dir_all(root.join(".trash")).unwrap();
    fs::write(root.join(".trash/deleted-1-a.txt"), "old").unwrap();
    let workspace = Workspace::open(&root).unwrap();
    assert!(!root.join(".trash").exists());
    let (path, trash_path) = ("a.txt".into(), ".trash/deleted-1-a.txt".into());
    workspace.apply(&ChangeKind::FileTrashed { path, trash_path }, true).unwrap();
    assert_eq!(workspace.read("a.txt").unwrap(), "old");
}

/// A command could make one before the next start.
#[test]
fn a_link_is_never_the_trash() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("home");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(folder.path().join("other")).unwrap();
    link_folder(folder.path().join("other"), root.join(".trash")).unwrap();
    let workspace = Workspace::open(&root).unwrap();
    workspace.write("a.txt", "a").unwrap();
    assert!(workspace.delete("a.txt").is_err());
    assert_eq!(fs::read_dir(folder.path().join("other")).unwrap().count(), 0);
}
