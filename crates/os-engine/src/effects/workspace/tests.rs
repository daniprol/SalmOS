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

#[test]
fn a_copy_never_leaves_the_workspace_or_goes_into_itself() {
    let (folder, workspace) = workspace();
    fs::write(folder.path().join("secret.txt"), "secret").unwrap();
    workspace.write("docs/a.txt", "a").unwrap();
    link_folder(folder.path(), workspace.root().join("up")).unwrap();
    link_folder(workspace.root().join("docs"), workspace.root().join("again")).unwrap();
    let copy = |path: &str, new_path: &str| {
        let command = Command::CopyPath { path: path.into(), new_path: new_path.into() };
        workspace.check(&command)?;
        workspace.copy(path, new_path)
    };
    for (path, new_path) in [
        ("up/secret.txt", "mine.txt"),
        ("../secret.txt", "mine.txt"),
        ("docs/a.txt", "up/a.txt"),
        ("docs/a.txt", "../a.txt"),
        ("docs/a.txt", ".trash/a.txt"),
        (".", "all"),
        ("docs", "docs/docs"),
        ("docs", "docs/x/docs"),
        ("docs", "again/docs"),
        ("nothing", "x"),
    ] {
        assert!(copy(path, new_path).is_err(), "{path} to {new_path}");
    }
    assert!(!workspace.exists("mine.txt") && !workspace.exists("docs/docs"));

    let (path, _) = copy("docs", "docs").unwrap();
    let mut kept = None;
    assert_eq!(path, "docs (2)");
    assert_eq!(workspace.read("docs (2)/a.txt").unwrap(), "a");
    workspace.write("docs (2)/new.txt", "new").unwrap();
    workspace.unmake(&path, &mut kept, true).unwrap();
    assert!(!workspace.exists("docs (2)"));
    workspace.unmake(&path, &mut kept, false).unwrap();
    assert_eq!(workspace.read("docs (2)/new.txt").unwrap(), "new", "later work comes back too");
}

#[test]
fn a_long_name_is_whole_again_after_the_bin() {
    let (_folder, workspace) = workspace();
    let name = format!("{}.txt", "é".repeat(120));
    fs::write(workspace.root().join(&name), "x").unwrap();
    workspace.delete(&name).unwrap();
    let entry = workspace.list_bin().unwrap()["entries"][0].clone();
    assert_eq!(entry["name"], *name);
    assert_eq!(workspace.restore(entry["item"].as_str().unwrap()).unwrap().0, name);
}

#[test]
fn the_bin_shows_only_what_was_deleted() {
    let (_folder, workspace) = workspace();
    for path in ["a.txt", "docs/a.txt"] {
        workspace.write(path, path).unwrap();
        workspace.delete(path).unwrap();
    }
    fs::write(workspace.trash.join("undone-9-b.txt"), "").unwrap();
    let listed = workspace.list_bin().unwrap();
    let mut entries = listed["entries"].as_array().unwrap().clone();
    entries.sort_by_key(|entry| entry["path"].to_string());
    let paths: Vec<_> = entries.iter().map(|entry| (&entry["name"], &entry["path"])).collect();
    assert_eq!(
        paths,
        [(&json!("a.txt"), &json!("a.txt")), (&json!("a.txt"), &json!("docs/a.txt"))]
    );
    assert_eq!(entries[0]["deleted"].as_str().unwrap().len(), "2026-12-25 19:30".len());

    // Somebody has the name now.
    workspace.write("a.txt", "new").unwrap();
    let item = entries[0]["item"].as_str().unwrap();
    assert_eq!(workspace.restore(item).unwrap().0, "a (2).txt");
    assert_eq!(
        workspace.read("a.txt").unwrap() + &workspace.read("a (2).txt").unwrap(),
        "newa.txt"
    );
    for wrong in ["undone-9-b.txt", "../a.txt", "", ".", "from-1", "deleted-1-../../a.txt"] {
        assert!(workspace.restore(wrong).is_err(), "{wrong}");
        assert!(workspace.empty_bin(&[wrong.to_string()]).is_err(), "{wrong}");
    }
    assert!(workspace.restore(item).is_err());
    assert!(workspace.empty_bin(&[item.to_string()]).is_ok(), "it is gone, as wanted");
    assert!(workspace.exists("a.txt"));
}

/// A program that a command left behind could put a link there, just after SalmOS looked where the path leads.
#[cfg(target_os = "linux")]
#[test]
fn a_link_that_somebody_puts_there_just_now_is_not_followed() {
    if !crate::effects::confine::is_possible() {
        return;
    }
    let (folder, workspace) = workspace();
    let outside = folder.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("a.txt"), "secret").unwrap();
    workspace.write("d/a.txt", "mine").unwrap();
    let old = workspace.inside("d/a.txt").unwrap();
    let new = workspace.inside("d/new.txt").unwrap();
    let later = workspace.inside("e/new.txt").unwrap();
    fs::rename(workspace.root().join("d"), workspace.root().join("moved")).unwrap();
    for name in ["d", "e"] {
        link_folder(&outside, workspace.root().join(name)).unwrap();
    }

    assert_eq!(fs::read_to_string(&old).unwrap(), "mine");
    fs::write(&new, "x").unwrap();
    fs::remove_file(&old).unwrap();
    assert!(fs::write(&later, "x").is_err(), "its folder was not there yet");
    assert_eq!(fs::read_to_string(outside.join("a.txt")).unwrap(), "secret");
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
}
