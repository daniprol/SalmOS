//! Copies of a folder: what is in them, what counts as a change, and what keeping does.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use os_core::{BranchChange, BranchFile, DiffKind};
use tempfile::TempDir;

use super::compare::Comparison;
use super::{folder, keep, settling};
use crate::effects::links::link_file;
#[cfg(unix)]
use crate::effects::test_shell::Closed;
use crate::effects::{Workspace, confine};

/// A person with some files, and an agent with a copy of them.
struct Copied {
    _home: TempDir,
    mine: Workspace,
    folder: PathBuf,
    copy: Workspace,
    left_out: Vec<String>,
}

impl Copied {
    fn of(files: &[(&str, &str)]) -> Copied {
        let home = TempDir::new().unwrap();
        let mine = Workspace::open(&home.path().join("home")).unwrap();
        files.iter().for_each(|(path, text)| write(&mine, path, text));
        let folder = folder::place(&mine).join("copy-1");
        let made = folder::make(&mine, &folder).unwrap();
        let (copy, left_out) = (made.workspace, made.left_out);
        Copied { _home: home, mine, folder, copy, left_out }
    }

    fn files(&self) -> Vec<BranchFile> {
        Comparison::new(&self.mine, &self.folder).unwrap().files(&self.mine).0
    }

    /// `(path, how it changed, whether the person changed it too)`
    fn changes(&self) -> Vec<(String, BranchChange, bool)> {
        self.files().into_iter().map(|it| (it.path, it.change, it.is_conflict)).collect()
    }

    fn keep(&self, leave: &[&str], replace: &[&str]) -> Result<os_core::ChangeKind, String> {
        let all = |paths: &[&str]| paths.iter().map(|it| it.to_string()).collect::<Vec<_>>();
        let kept = keep::keep(&self.mine, &self.folder, &all(leave), &all(replace));
        kept.map(|(change, _)| change).map_err(|error| error.to_string())
    }

    fn mine(&self, path: &str) -> Option<String> {
        read(&self.mine, path)
    }
}

fn write(workspace: &Workspace, path: &str, text: &str) {
    let full = workspace.root().join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn read(workspace: &Workspace, path: &str) -> Option<String> {
    fs::read_to_string(workspace.root().join(path)).ok()
}

fn remove(workspace: &Workspace, path: &str) {
    fs::remove_file(workspace.root().join(path)).unwrap();
}

#[test]
fn a_copy_has_everything_but_private_files() {
    let it = Copied::of(&[
        ("a.txt", "a"),
        ("b/c.txt", "c"),
        (".env", "KEY=1"),
        (".git/config", "[user]"),
        (".git/HEAD", "main"),
        ("target/CACHEDIR.TAG", ""),
        ("target/debug/app", "x"),
    ]);
    assert_eq!(
        (read(&it.copy, "a.txt"), read(&it.copy, "b/c.txt")),
        (Some("a".into()), Some("c".into()))
    );
    assert_eq!(read(&it.copy, ".git/HEAD").as_deref(), Some("main"));
    for path in [".env", ".git/config", "target"] {
        assert!(!it.copy.exists(path), "{path}");
    }
    assert_eq!(it.left_out, [".env"], "nobody misses the others");
    assert_eq!(it.changes(), [], "what is not there was not deleted");
    write(&it.copy, ".env", "KEY=2");
    assert_eq!(it.changes(), [], "and it can't come back over the real one");
}

#[test]
fn every_kind_of_change_is_found() {
    let it =
        Copied::of(&[("a.txt", "1\n2\n"), ("b.txt", "bye"), ("old/c.txt", "moved"), ("same", "s")]);
    write(&it.copy, "a.txt", "1\n3\n");
    remove(&it.copy, "b.txt");
    write(&it.copy, "new/d.txt", "d");
    fs::rename(it.copy.root().join("old/c.txt"), it.copy.root().join("new/c.txt")).unwrap();
    write(&it.copy, "same", "s");
    fs::create_dir(it.copy.root().join("empty")).unwrap();
    use BranchChange::{Added, Changed, Removed};
    let expected = [
        ("a.txt", Changed),
        ("b.txt", Removed),
        ("empty", Added),
        ("new/c.txt", Changed),
        ("new/d.txt", Added),
    ];
    assert_eq!(it.changes(), expected.map(|(path, change)| (path.to_string(), change, false)));
    let files = it.files();
    let kinds: Vec<_> = files[0].lines.iter().map(|line| line.kind).collect();
    assert_eq!(kinds, [DiffKind::Same, DiffKind::Removed, DiffKind::Added]);
    assert_eq!((files[0].lines_added, files[0].lines_removed), (1, 1));
    assert_eq!((files[2].files, files[3].was.as_deref()), (0, Some("old/c.txt")));
}

#[test]
fn a_change_right_after_the_copy_is_found_on_both_sides() {
    // The same size, and maybe the same time.
    let it = Copied::of(&[("a", "1"), ("b", "1")]);
    write(&it.copy, "a", "2");
    write(&it.copy, "b", "2");
    write(&it.mine, "b", "3");
    let changed = BranchChange::Changed;
    assert_eq!(it.changes(), [("b".into(), changed, true), ("a".into(), changed, false)]);
}

#[test]
fn thousands_of_packages_are_one_line() {
    let it = Copied::of(&[("a.txt", "a")]);
    for number in 0..20 {
        write(&it.copy, &format!("web/node_modules/{number}.js"), "x");
    }
    write(&it.copy, ".git/hooks/pre-commit", "rm -r ~");
    write(&it.copy, ".git/index", "x");
    let files: Vec<_> = it.files().into_iter().map(|it| (it.path, it.files)).collect();
    let expected = [(".git/hooks/pre-commit", 1), (".git", 1), ("web/node_modules", 20)];
    assert_eq!(
        files,
        expected.map(|(path, files)| (path.to_string(), files)),
        "a hook is a program"
    );
}

#[test]
fn keeping_is_one_change_that_goes_back_and_forward() {
    let it = Copied::of(&[("a.txt", "1"), ("b.txt", "bye"), ("old/c.txt", "moved"), ("mine", "x")]);
    write(&it.copy, "a.txt", "22");
    remove(&it.copy, "b.txt");
    fs::rename(it.copy.root().join("old"), it.copy.root().join("new")).unwrap();
    write(&it.copy, "new/d.txt", "d");
    write(&it.mine, "mine", "of the person");
    let change = it.keep(&[], &[]).unwrap();
    let now = |path: &str| it.mine(path);
    let is_kept = || {
        assert_eq!((now("a.txt").as_deref(), now("b.txt")), (Some("22"), None));
        assert_eq!(
            (now("new/c.txt").as_deref(), now("new/d.txt").as_deref()),
            (Some("moved"), Some("d"))
        );
        assert!(!it.mine.exists("old"));
    };
    is_kept();
    assert_eq!(it.changes(), [], "now both are the same");
    it.mine.apply(&change, true).unwrap();
    assert_eq!((now("a.txt").as_deref(), now("b.txt").as_deref()), (Some("1"), Some("bye")));
    assert_eq!(now("old/c.txt").as_deref(), Some("moved"));
    assert!(!it.mine.exists("new"));
    it.mine.apply(&change, false).unwrap();
    is_kept();
    assert_eq!(now("mine").as_deref(), Some("of the person"));
}

#[test]
fn the_person_leaves_some_of_it() {
    let it = Copied::of(&[("a", "1"), ("b/c", "1"), ("d", "move me")]);
    write(&it.copy, "a", "22");
    write(&it.copy, "b/c", "22");
    write(&it.copy, "b/e", "22");
    fs::rename(it.copy.root().join("d"), it.copy.root().join("f")).unwrap();
    it.keep(&["b", "f"], &[]).unwrap();
    assert_eq!((it.mine("a").unwrap(), it.mine("b/c").unwrap()), ("22".into(), "1".into()));
    assert!(it.mine("d").is_some() && it.mine("f").is_none() && it.mine("b/e").is_none());
    assert_eq!(
        it.keep(&["b", "f"], &[]).unwrap_err(),
        "invalid data: there is nothing left to keep"
    );
}

#[test]
fn what_both_changed_needs_a_decision() {
    let it = Copied::of(&[("a", "1"), ("b", "1"), ("c", "1")]);
    for path in ["a", "b", "c", "new"] {
        write(&it.copy, path, "agent");
    }
    write(&it.mine, "a", "person");
    write(&it.mine, "new", "person too");
    remove(&it.mine, "b");
    let error = it.keep(&[], &["a"]).unwrap_err();
    assert_eq!(error, "file error: you changed b, new too. Decide which version you want");
    assert_eq!((it.mine("a").unwrap(), it.mine("c").unwrap()), ("person".into(), "1".into()));
    let change = it.keep(&["new"], &["a", "b"]).unwrap();
    assert_eq!(it.mine("new").unwrap(), "person too");
    for path in ["a", "b", "c"] {
        assert_eq!(it.mine(path).unwrap(), "agent");
    }
    it.mine.apply(&change, true).unwrap();
    assert_eq!((it.mine("a").unwrap(), it.mine("b")), ("person".into(), None));
}

#[test]
fn a_file_can_take_the_place_of_a_folder_and_the_other_way_round() {
    let it = Copied::of(&[("a", "file"), ("b/c", "in it")]);
    remove(&it.copy, "a");
    write(&it.copy, "a/new", "1");
    fs::remove_dir_all(it.copy.root().join("b")).unwrap();
    write(&it.copy, "b", "2");
    let change = it.keep(&[], &[]).unwrap();
    assert_eq!((it.mine("a/new").unwrap(), it.mine("b").unwrap()), ("1".into(), "2".into()));
    it.mine.apply(&change, true).unwrap();
    assert_eq!((it.mine("a").unwrap(), it.mine("b/c").unwrap()), ("file".into(), "in it".into()));
    // Half of it does not work, and then nothing happens.
    it.keep(&["b/c"], &[]).unwrap_err();
    assert_eq!((it.mine("a").unwrap(), it.mine("b/c").unwrap()), ("file".into(), "in it".into()));
}

#[test]
fn a_link_of_the_agent_never_gets_out() {
    let it = Copied::of(&[("a", "1"), ("b/c", "1")]);
    let secret = it.mine.root().with_file_name("secret");
    fs::write(&secret, "secret").unwrap();
    remove(&it.copy, "a");
    link_file(secret.to_str().unwrap(), it.copy.root().join("a")).unwrap();
    link_file(secret.to_str().unwrap(), it.copy.root().join("new")).unwrap();
    assert_eq!(it.changes(), []);
    assert!(it.keep(&[], &[]).is_err());
    assert_eq!(it.mine("a").unwrap(), "1");
    // Nor does one in the workspace lead the new files out of it.
    let elsewhere = TempDir::new().unwrap();
    fs::remove_dir_all(it.mine.root().join("b")).unwrap();
    crate::effects::links::link_folder(elsewhere.path(), it.mine.root().join("b")).unwrap();
    write(&it.copy, "b/c", "22");
    assert!(it.keep(&[], &["b"]).is_err());
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn links_inside_of_the_workspace_are_copied() {
    let home = TempDir::new().unwrap();
    let mine = Workspace::open(&home.path().join("home")).unwrap();
    write(&mine, "a", "1");
    std::os::unix::fs::symlink("a", mine.root().join("b")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", mine.root().join("c")).unwrap();
    let made = folder::make(&mine, &home.path().join("copy")).unwrap();
    assert_eq!(read(&made.workspace, "b").as_deref(), Some("1"));
    assert!(!made.workspace.root().join("c").is_symlink());
}

/// What an agent left running still has the old files open.
#[test]
fn after_the_work_nothing_reaches_what_the_person_keeps() {
    if !confine::is_possible() {
        return;
    }
    let it = Copied::of(&[("a.txt", "a"), ("b/c.txt", "c"), ("d.txt", "d")]);
    write(&it.copy, "a.txt", "new");
    let old =
        |path: &str| fs::File::options().append(true).open(it.copy.root().join(path)).unwrap();
    let mut left = [old("a.txt"), old("d.txt")];
    settling::settle(&it.folder).unwrap();
    left.iter_mut().for_each(|file| file.write_all(b" swapped").unwrap());
    assert_eq!(it.changes(), [("a.txt".into(), BranchChange::Changed, false)]);
    it.keep(&[], &[]).unwrap();
    assert_eq!(
        (it.mine("a.txt").as_deref(), it.mine("d.txt").as_deref()),
        (Some("new"), Some("d"))
    );

    // The next agent there works on it, and then it is done again.
    settling::unsettle(&it.folder).unwrap();
    write(&it.copy, "b/c.txt", "more");
    settling::settle(&it.folder).unwrap();
    assert_eq!(read(&it.copy, "b/c.txt").as_deref(), Some("more"));
}

/// SalmOS ended just when the folders changed their names.
#[test]
fn a_copy_that_was_being_moved_is_still_there() {
    if !confine::is_possible() {
        return;
    }
    let it = Copied::of(&[("a.txt", "a")]);
    fs::rename(it.copy.root(), it.folder.join("old-files")).unwrap();
    settling::settle(&it.folder).unwrap();
    assert_eq!(it.changes(), []);
}

#[test]
fn a_new_setting_of_git_is_shown_because_it_can_start_programs() {
    let it = Copied::of(&[("a.txt", "a")]);
    let names = ["HEAD", "commondir", "config", "modules/lib/config", "objects/1"];
    names.iter().for_each(|name| write(&it.copy, &format!("p/.git/{name}"), "[core]"));
    let shown: Vec<_> = it.files().into_iter().map(|it| (it.path, it.lines.len())).collect();
    let expected = ["p/.git/commondir", "p/.git/config", "p/.git/modules/lib/config"];
    let expected = expected.map(|path| (path.to_string(), 1)).into_iter();
    assert_eq!(shown, expected.chain([("p/.git".to_string(), 0)]).collect::<Vec<_>>());
}

/// What Cargo built stays out, and nobody hears that it was deleted.
#[test]
fn a_folder_that_only_now_looks_built_loses_nothing() {
    let it = Copied::of(&[("docs/target/mine.txt", "mine")]);
    write(&it.copy, "docs/target/CACHEDIR.TAG", "");
    settling::settle(&it.folder).unwrap();
    assert_eq!(it.changes(), []);
}

/// The person would delete all of it with one click.
#[cfg(unix)]
#[test]
fn a_folder_that_can_not_be_read_is_not_gone() {
    let it = Copied::of(&[("d/a.txt", "a"), ("b.txt", "b")]);
    write(&it.copy, "b.txt", "new");
    let Some(closed) = Closed::new(&it.copy.root().join("d")) else { return };
    let error = Comparison::new(&it.mine, &it.folder).err().map(|error| error.to_string());
    assert!(error.is_some_and(|error| error.contains("can't read `d`")));
    assert!(it.keep(&[], &[]).is_err());
    if confine::is_possible() {
        assert!(settling::settle(&it.folder).is_err() && !settling::is_settled(&it.folder));
    }
    assert_eq!(it.mine("d/a.txt").as_deref(), Some("a"));
    drop(closed);
    assert_eq!(it.changes(), [("b.txt".into(), BranchChange::Changed, false)]);
}

#[cfg(unix)]
#[test]
fn a_folder_that_only_the_person_can_open_is_left_out() {
    let home = TempDir::new().unwrap();
    let mine = Workspace::open(&home.path().join("home")).unwrap();
    write(&mine, "d/a.txt", "a");
    let Some(_closed) = Closed::new(&mine.root().join("d")) else { return };
    let folder = folder::place(&mine).join("copy-1");
    let made = folder::make(&mine, &folder).unwrap();
    assert_eq!((made.left_out, made.workspace.exists("d")), (vec!["d".to_string()], false));
}

/// A person who keeps everything has to see everything.
#[test]
fn every_file_of_many_is_on_the_page() {
    let it = Copied::of(&[("photos/mine.jpg", "1"), ("a.txt", "a")]);
    for number in 0..400 {
        write(&it.copy, &format!("photos/2025/{number}.jpg"), "x");
        write(&it.copy, &format!("letters/{number}.txt"), "x");
    }
    write(&it.copy, "a.txt", "new");
    write(&it.copy, "photos/mine.jpg", "agent");
    write(&it.mine, "photos/mine.jpg", "person");
    write(&it.copy, "letters/.git/hooks/pre-commit", "rm -r ~");
    let comparison = Comparison::new(&it.mine, &it.folder).unwrap();
    let (files, more) = comparison.files(&it.mine);
    let rows: Vec<_> = files.iter().map(|it| (&*it.path, it.files)).collect();
    assert_eq!((rows[0], more), (("photos/mine.jpg", 1), 0), "a decision is never in a folder");
    assert_eq!(files.iter().map(|it| it.files).sum::<usize>(), comparison.differences.len());
    assert!(rows.contains(&("photos/2025", 400)), "{rows:?}");
    assert!(
        rows.contains(&("letters/.git/hooks/pre-commit", 1)),
        "a program is never in one either"
    );
    let folder = files.iter().find(|it| it.path == "photos/2025").unwrap();
    assert!(folder.lines.iter().any(|line| line.text == "photos/2025/399.jpg"));

    // Without a check mark, nothing of the folder is kept.
    it.keep(&["photos/2025", "photos/mine.jpg"], &[]).unwrap();
    assert!(it.mine("photos/2025/1.jpg").is_none() && it.mine("letters/399.txt").is_some());
}
