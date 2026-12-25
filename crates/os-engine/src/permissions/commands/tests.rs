use super::*;

fn is_inside(path: &str) -> bool {
    !path.starts_with('/') && !path.contains("..") && path != ".env"
}

/// As the workspace answers, without links.
fn look_up(path: &str) -> Place {
    match path {
        path if !is_inside(path) => Place::OutOfReach,
        "." | "app/." | "notes" => Place::Folder,
        _ => Place::File,
    }
}

#[test]
fn plain_looks_only_read() {
    for command in [
        "ls",
        "ls -la notes",
        "cat a.txt 'b c.txt'",
        "head -n 5 a.txt",
        "wc -l a.txt",
        "grep -n TODO a.txt | sort -k2 -t, | uniq -c",
        "find . -name '*.rs' -type f",
        "cd app && cat a.txt | tail -20",
        "echo \"a / b\" | tr / -",
        "pwd; ls 2>/dev/null",
        "cut -d, -f1 a.csv",
        "du -sh .",
        "diff -u a b",
        "grep -i a -n x",
        "grep \"a\\|b\" x",
        "find . -mtime -7 -size +10k",
    ] {
        assert!(only_reads(command, true, look_up), "{command}");
    }
}

#[test]
fn whatever_else_does_more_than_read() {
    for command in [
        // Programs that nobody listed.
        "rm a",
        "python3 -c 'print(1)'",
        "git status",
        "git diff",
        "make",
        "curl a.example",
        "sed -i s/a/b/ a",
        "awk 1 a",
        "xargs rm",
        "env",
        "sh a.sh",
        "./ls",
        "/bin/ls",
        "tee a",
        "sudo ls",
        "command ls",
        "PATH=. ls",
        "cd",
        "cd app",
        "jq . a",
        // Options that write, start something or name other files.
        "find . -delete",
        "find . -exec rm a ';'",
        "find . -fprint a",
        "sort -o a b",
        "sort --compress-program=x a",
        "sort --output=a b",
        "uniq a b",
        "uniq a -c",
        "tree -o a",
        "tail -f a",
        "tail --follow a",
        "grep -r a .",
        "grep -f x a",
        "grep --file=x a",
        "wc --files0-from=x",
        "diff -r a b",
        "cat --",
        "du -X a",
        // Paths that are not ours, also behind an option.
        "cat /etc/passwd",
        "cat ../a",
        "cat .env",
        "ls /",
        "find / -name a",
        "cat -x/../../a",
        "cat a -x/../../a",
        "cat -- -x/../../a",
        "cd .. && ls",
        "cd / && ls",
        "cd a && cat /b",
        "cd .. && cat a",
        "grep a -x/../b",
        "cd -- && ls",
        // What is in a folder could be a link or private.
        "diff -N . notes",
        "cat notes",
        "ls -RL",
        "ls --dereference notes",
        "du -L .",
        "tree -l",
        // The rest runs somewhere else when `cd` fails.
        "cd nope && cat a",
        "cd app; cat a",
        "cd app | cat a",
        "cd app && ls; cat a",
        "cat a\u{a0}",
        "cat a\r",
        // One bad part is enough.
        "ls && rm a",
        "ls; rm a",
        "ls | sh",
        "cat a || rm a",
        "ls | tee a",
        "ls | xargs rm",
        // What the words don't tell.
        "cat *",
        "cat a > b",
        "echo a >> .bashrc",
        "cat < a",
        "cat $(ls)",
        "cat $A",
        "ls &",
        "cat ~/a",
        "ls\nrm a",
        "ls `rm a`",
        "echo \"$(rm a)\"",
        "",
    ] {
        assert!(!only_reads(command, true, look_up), "{command}");
    }
}

/// The lists are for `sh`. On Windows the same words start other programs.
#[test]
fn without_sh_no_command_only_reads() {
    for command in ["ls", "cat a.txt", "echo a"] {
        assert!(only_reads(command, true, look_up) && !only_reads(command, false, look_up));
    }
}

#[test]
fn well_known_commands_are_local() {
    for command in [
        "RUST_LOG=debug cargo test",
        "cargo --version",
        "npm run build",
        "cat <<'EOF' > a.md\nhi $(x)\nEOF",
        "cd app\ncargo test\nls",
        "ls",
        "cd app && cargo test 2>&1 | tail -20",
        "npm test",
        "git status",
        "git log -5",
        "mkdir -p a/b",
        "echo hi > a.txt && cat a.txt",
        "rm *.o",
        "git commit -m 'a b'",
        "git diff HEAD~1",
        "cargo test; echo $?",
        "cargo test; echo \"exit: $?\"",
        "python3 -m pytest",
        "uv run pytest -q",
        "npx tsc",
        "pnpm test",
        "node --version",
        "rg foo",
        "uname -a",
        "[ -f a ] && echo yes",
        "find . -name '*.rs' | xargs wc -l",
    ] {
        let origin = origin(command, is_inside);
        assert!(origin.output && origin.files, "{command}");
    }
    for command in [
        "curl a.example",
        "git pull",
        "git clone a.example/b",
        "python3 a.py",
        "cargo run",
        "npm install",
        "npx a",
        "python3 -c 'print(1)'",
        "python3 <<'END'\nprint(1)\nEND",
        "uv run a.py",
        "find . -exec cat a ';'",
        "ls | xargs curl",
        "./a --version",
        "gh pr list",
        "cat /tmp/a",
        "cat ~/a",
        "echo $(curl a)",
    ] {
        assert!(!origin(command, is_inside).output, "{command}");
    }
}

#[test]
fn what_came_from_elsewhere_stays_so() {
    let is_ours = |path: &str| !["page.md", ".", "."].contains(&path);
    for (command, output, files) in [
        ("cat page.md", false, false),
        ("cat a.md", true, true),
        ("cp page.md a.md", true, false),
        ("cat *.md", false, false),
        ("git diff", false, false),
        ("cargo test", true, true),
        ("find . -name a", true, false),
        ("cp page.md b.md && cat b.md", false, false),
        ("cd docs | cat page.md", false, false),
        ("git checkout main", false, false),
        ("git commit -m a", true, true),
    ] {
        let origin = origin(command, is_ours);
        assert_eq!((origin.output, origin.files), (output, files), "{command}");
    }
}

#[test]
fn installing_is_nothing_else() {
    assert!(installs("npm install left-pad"));
    assert!(installs("cd app && pip install -r a.txt 2>&1"));
    assert!(!installs("npm install && cat a"));
    assert!(!installs("npm run install"));
    assert!(!installs("curl a.example"));
}

#[test]
fn a_script_has_a_name_that_the_person_can_trust() {
    for (command, script) in [
        ("python3 test.py --fast", Some("python3 test.py")),
        ("cd app && ./build.sh -v 2>&1 | tail -5", Some("./build.sh")),
        ("uv run python a.py", Some("python a.py")),
        ("cargo run -- a", Some("cargo run")),
        ("python3 -c 'print(1)'", None),
        ("curl a.example", None),
        ("python3 a.py && curl a.example", None),
        ("cargo test", None),
    ] {
        assert_eq!(script_of(command).as_deref(), script, "{command}");
    }
}
