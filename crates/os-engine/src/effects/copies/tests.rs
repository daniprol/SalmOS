use std::fs::File;

use super::*;
#[cfg(unix)]
use crate::effects::test_shell::Closed;
use crate::effects::workspace::Workspace;

fn workspace() -> (tempfile::TempDir, Workspace) {
    let folder = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(&folder.path().join("home")).unwrap();
    (folder, workspace)
}

fn swaps(change: &ChangeKind) -> (Vec<&str>, Vec<&str>) {
    let ChangeKind::FilesChanged { files, missed, .. } = change else { panic!("{change:?}") };
    (files.iter().map(|it| &*it.path).collect(), missed.iter().map(|it| &**it).collect())
}

#[cfg(unix)]
fn make_program(path: &Path) {
    let permissions = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(path, permissions).unwrap();
}

#[cfg(unix)]
fn is_program(details: &Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&details.permissions()) & 0o777 == 0o755
}

/// There the name of a file says what it is.
#[cfg(windows)]
fn make_program(_: &Path) {}

#[cfg(windows)]
fn is_program(_: &Metadata) -> bool {
    true
}

#[test]
fn everything_that_a_command_did_goes_back_and_forward() {
    let (_folder, workspace) = workspace();
    let at = |path: &str| workspace.root().join(path);
    fs::create_dir_all(at("photos/old")).unwrap();
    fs::create_dir(at("empty")).unwrap();
    // Not a text, and a program.
    fs::write(at("photos/old/a.jpg"), [255, 0, 254]).unwrap();
    fs::write(at("tool.sh"), "echo 1").unwrap();
    make_program(&at("tool.sh"));
    fs::write(at("same.txt"), "same").unwrap();
    fs::write(at("was-file"), "file").unwrap();
    let time = fs::metadata(at("tool.sh")).unwrap().modified().unwrap();

    let copies = Copies::new(&workspace).unwrap();
    fs::remove_dir_all(at("photos")).unwrap();
    fs::remove_dir(at("empty")).unwrap();
    // As long as before, and maybe at the same time.
    fs::write(at("tool.sh"), "echo 2").unwrap();
    fs::remove_file(at("was-file")).unwrap();
    fs::create_dir_all(at("was-file/deep")).unwrap();
    fs::write(at("was-file/deep/new.txt"), "new").unwrap();
    let change = copies.finish().unwrap();
    let paths = ["photos/old/a.jpg", "tool.sh", "was-file", "was-file/deep/new.txt"];
    assert_eq!(swaps(&change), (paths.to_vec(), vec![]));

    for _ in 0..2 {
        workspace.apply(&change, true).unwrap();
        assert_eq!(fs::read(at("photos/old/a.jpg")).unwrap(), [255, 0, 254]);
        assert_eq!(fs::read_to_string(at("tool.sh")).unwrap(), "echo 1");
        let details = fs::metadata(at("tool.sh")).unwrap();
        assert!(is_program(&details));
        assert_eq!(details.modified().unwrap(), time);
        assert_eq!(fs::read_to_string(at("was-file")).unwrap(), "file");
        assert!(at("empty").is_dir());

        workspace.apply(&change, false).unwrap();
        assert_eq!(fs::read_to_string(at("tool.sh")).unwrap(), "echo 2");
        assert_eq!(fs::read_to_string(at("was-file/deep/new.txt")).unwrap(), "new");
        assert!(!at("photos").exists() && !at("empty").exists());
    }
}

#[test]
fn a_command_that_changed_nothing_leaves_nothing() {
    let (_folder, workspace) = workspace();
    fs::write(workspace.root().join("a.txt"), "a").unwrap();
    assert_eq!(Copies::new(&workspace).unwrap().finish(), None);
    assert_eq!(fs::read_dir(workspace.trash()).unwrap().count(), 0);

    // A crash while a command runs.
    Copies::new(&workspace).unwrap();
    assert_eq!(fs::read_dir(workspace.trash()).unwrap().count(), 1);
    Workspace::open(workspace.root()).unwrap();
    assert_eq!(fs::read_dir(workspace.trash()).unwrap().count(), 0);
}

#[test]
fn undo_leaves_newer_work_alone() {
    let (_folder, workspace) = workspace();
    let at = |path: &str| workspace.root().join(path);
    fs::write(at("a.txt"), "one").unwrap();
    fs::write(at("b.txt"), "one").unwrap();
    let copies = Copies::new(&workspace).unwrap();
    fs::write(at("a.txt"), "two!").unwrap();
    fs::write(at("b.txt"), "two!").unwrap();
    let change = copies.finish().unwrap();
    fs::write(at("b.txt"), "my own").unwrap();
    assert!(workspace.apply(&change, true).is_err());
    assert_eq!(fs::read_to_string(at("a.txt")).unwrap(), "two!", "all files or none");
    assert_eq!(fs::read_to_string(at("b.txt")).unwrap(), "my own");
}

#[test]
fn a_file_that_undo_wrote_again_is_still_the_same() {
    let (_folder, workspace) = workspace();
    let text = || fs::read_to_string(workspace.root().join("a.txt")).unwrap();
    let written = workspace.write("a.txt", "one").unwrap().unwrap();
    let copies = Copies::new(&workspace).unwrap();
    fs::write(workspace.root().join("a.txt"), "two!").unwrap();
    let command = copies.finish().unwrap();
    let last = workspace.write("a.txt", "three").unwrap().unwrap();

    for _ in 0..2 {
        for change in [&last, &command, &written] {
            workspace.apply(change, true).unwrap();
        }
        assert!(!workspace.root().join("a.txt").exists());
        for (change, expected) in [(&written, "one"), (&command, "two!"), (&last, "three")] {
            workspace.apply(change, false).unwrap();
            assert_eq!(text(), expected);
        }
    }
    workspace.apply(&last, true).unwrap();
    fs::write(workspace.root().join("a.txt"), "mine").unwrap();
    assert!(workspace.apply(&command, true).is_err(), "as long, but another text");
}

#[test]
fn a_file_without_a_copy_is_named() {
    let (_folder, workspace) = workspace();
    let at = |path: &str| workspace.root().join(path);
    File::create(at("film.mp4")).unwrap().set_len(MAX_FILE_BYTES + 1).unwrap();
    fs::write(at("a.txt"), "one").unwrap();
    let copies = Copies::new(&workspace).unwrap();
    fs::remove_file(at("film.mp4")).unwrap();
    fs::remove_file(at("a.txt")).unwrap();
    let change = copies.finish().unwrap();
    assert_eq!(swaps(&change), (vec!["a.txt"], vec!["film.mp4"]));
    let error = workspace.apply(&change, true).unwrap_err().to_string();
    assert!(error.contains("no copy of film.mp4"), "{error}");
    assert_eq!(fs::read_to_string(at("a.txt")).unwrap(), "one");
}

#[test]
fn what_others_changed_meanwhile_is_not_part_of_the_command() {
    let (_folder, workspace) = workspace();
    let at = |path: &str| workspace.root().join(path);
    let copies = Copies::new(&workspace).unwrap();
    fs::create_dir(at("notes")).unwrap();
    fs::write(at("notes/mine.txt"), "x").unwrap();
    fs::write(at("a.txt"), "x").unwrap();
    let change = copies.finish().unwrap();
    let rest = without(change.clone(), &["notes".into()]).unwrap();
    assert_eq!(swaps(&rest).0, ["a.txt"]);
    assert_eq!(without(change, &["notes".into(), "a.txt".into()]), None);
}

/// Its files are not gone, and not new when it can be read again.
#[cfg(unix)]
#[test]
fn a_folder_that_can_not_be_read_loses_nothing() {
    let (_folder, workspace) = workspace();
    workspace.write("d/a.txt", "a").unwrap();
    workspace.write("b.txt", "b").unwrap();
    let copies = Copies::new(&workspace).unwrap();
    workspace.write("b.txt", "new").unwrap();
    let Some(closed) = Closed::new(&workspace.root().join("d")) else { return };
    let change = copies.finish().unwrap();
    assert_eq!(swaps(&change), (vec!["b.txt"], vec!["d/a.txt"]));
    let copies = Copies::new(&workspace).unwrap();
    drop(closed);
    assert_eq!(copies.finish(), None);
}
