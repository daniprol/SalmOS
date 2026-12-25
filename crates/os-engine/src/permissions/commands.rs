//! What is known about a shell command before it runs. Two short lists of programs, and whatever is on
//! neither of them could do anything.
//!
//! [`only_reads`] is the promise behind Auto, so it is strict: an option that is not listed makes the
//! person decide. [`is_local`] and [`installs`] only say where the output comes from. The agent has no
//! reason to fool them, because once it reads the words of somebody else it asks anyway.

use super::shell_line::Line;

/// A program that can't write, start another program or use the network, as long as its options are
/// among these.
struct Reader {
    name: &'static str,
    /// The letters that its short options may have. `None` for all options.
    options: Option<&'static str>,
    /// Its other words are no paths.
    is_text: bool,
    /// How many words it may have besides options.
    max_words: usize,
}

const fn reader(name: &'static str, options: &'static str) -> Reader {
    Reader { name, options: Some(options), is_text: false, max_words: usize::MAX }
}

const fn text(name: &'static str) -> Reader {
    Reader { name, options: None, is_text: true, max_words: usize::MAX }
}

/// Not here for a reason: `git` runs programs that the settings of a repository name, `sed` and `awk`
/// can start others, and `grep -r` would look into private files.
const READERS: [Reader; 20] = [
    Reader { options: None, ..reader("ls", "") },
    Reader { options: None, ..reader("cat", "") },
    Reader { options: None, ..reader("head", "") },
    Reader { options: None, ..reader("cut", "") },
    // Without `-f`, which never ends.
    reader("tail", "cnqv0123456789"),
    reader("wc", "clmwL"),
    reader("grep", "ABCEFHLcehilmnoqsvwx0123456789"),
    // Without `-o`, which writes a file.
    reader("sort", "bdfghiknrstuV0123456789,."),
    // The second word would be a file to write.
    Reader { max_words: 1, ..reader("uniq", "cdiu") },
    reader("diff", "BNbiquwy0123456789"),
    reader("du", "acdhs0123456789"),
    reader("tree", "CLadfis0123456789"),
    reader("sha256sum", "b"),
    reader("md5sum", "b"),
    text("echo"),
    text("tr"),
    text("basename"),
    text("dirname"),
    Reader { options: Some(""), max_words: 0, ..text("pwd") },
    Reader { options: Some(""), max_words: 0, ..text("whoami") },
];

/// What `find` may do: it can also delete files and start programs.
const FIND: [&str; 12] = [
    "-name",
    "-iname",
    "-path",
    "-type",
    "-maxdepth",
    "-mindepth",
    "-size",
    "-mtime",
    "-mmin",
    "-empty",
    "-o",
    "-print",
];

/// Programs whose output is about files here, besides those above. Some are only local with one of
/// these first words.
const LOCAL: [(&str, &[&str]); 30] = [
    ("cargo", &["build", "check", "clippy", "doc", "fmt", "test"]),
    ("git", &GIT),
    ("go", &["build", "fmt", "test", "vet"]),
    ("npm", &["test"]),
    ("awk", &[]),
    ("chmod", &[]),
    ("clang", &[]),
    ("cmp", &[]),
    ("cp", &[]),
    ("date", &[]),
    ("eslint", &[]),
    ("false", &[]),
    ("file", &[]),
    ("gcc", &[]),
    ("javac", &[]),
    ("jq", &[]),
    ("ln", &[]),
    ("mkdir", &[]),
    ("mv", &[]),
    ("mypy", &[]),
    ("prettier", &[]),
    ("printf", &[]),
    ("pytest", &[]),
    ("rm", &[]),
    ("ruff", &[]),
    ("rustc", &[]),
    ("sed", &[]),
    ("touch", &[]),
    ("true", &[]),
    ("tsc", &[]),
];
const GIT: [&str; 18] = [
    "add",
    "blame",
    "branch",
    "checkout",
    "commit",
    "diff",
    "grep",
    "init",
    "log",
    "ls-files",
    "mv",
    "restore",
    "rev-parse",
    "rm",
    "show",
    "stash",
    "status",
    "switch",
];

/// Programs that say something about files, but not what is in them.
const NAMES_ONLY: [&str; 16] = [
    "basename", "chmod", "cp", "dirname", "du", "echo", "find", "ln", "ls", "mkdir", "mv", "pwd",
    "rm", "touch", "tree", "wc",
];

/// Programs that get packages from the network, and what they need for that.
const INSTALLERS: [(&str, &[&str]); 7] = [
    ("npm", &["install", "ci", "i"]),
    ("pnpm", &["install", "add"]),
    ("yarn", &["install", "add"]),
    ("pip", &["install"]),
    ("pip3", &["install"]),
    ("cargo", &["add", "fetch"]),
    ("uv", &["add", "sync"]),
];

/// Whether a command certainly does nothing but read files that `may_read` allows.
pub fn only_reads(command: &str, may_read: impl Fn(&str) -> bool) -> bool {
    let Some(line) = Line::parse(command) else { return false };
    // A path with a `cd` in front could be a link.
    let folder = line.path(".");
    !line.is_vague
        && may_read(&folder)
        && line
            .programs
            .iter()
            .all(|words| program_only_reads(words, |word| may_read(&line.path(word))))
}

fn program_only_reads(words: &[String], may_read: impl Fn(&str) -> bool) -> bool {
    let Some((name, words)) = words.split_first() else { return false };
    let is_option = |word: &&String| word.starts_with('-') && word.len() > 1;
    if name == "find" {
        let mut options = words.iter().filter(is_option);
        let mut paths = words.iter().filter(|word| !is_option(word));
        return options.all(|word| FIND.contains(&word.as_str()))
            && paths.all(|word| may_read(word));
    }
    let Some(reader) = READERS.iter().find(|reader| reader.name == name) else { return false };
    // Some systems take everything after the first other word for a path, also with a `-`.
    let count = words.iter().take_while(is_option).count();
    let (options, others) = words.split_at(count);
    let is_known = |word: &String| match reader.options {
        Some(letters) => word[1..].chars().all(|letter| letters.contains(letter)),
        None => word != "--" && !word.contains('/'),
    };
    options.iter().all(is_known)
        && others.len() <= reader.max_words
        && (reader.is_text || !others.iter().any(|word| is_option(&word)))
        && (reader.is_text || others.iter().all(|word| may_read(word)))
}

/// Whether the output of a command, and the files that it writes, come from this computer. `is_ours`
/// says no for a path outside of the workspace and for a file that got something from elsewhere.
pub struct Origin {
    pub output: bool,
    pub files: bool,
}

pub fn origin(command: &str, is_ours: impl Fn(&str) -> bool) -> Origin {
    let nowhere = Origin { output: false, files: false };
    let Some(line) = Line::parse(command) else { return nowhere };
    let mut origin = Origin { output: true, files: true };
    for words in &line.programs {
        let Some((name, words)) = words.split_first() else { return nowhere };
        let first = words.iter().find(|word| !word.starts_with('-')).map_or("", String::as_str);
        let is_reader = name == "find" || READERS.iter().any(|reader| reader.name == name);
        let mut local = LOCAL.iter().filter(|(local, _)| local == name);
        if !is_reader && !local.any(|(_, firsts)| firsts.is_empty() || firsts.contains(&first)) {
            return nowhere;
        }
        // These look at everything in the folder without saying so.
        let looks_around = line.is_vague
            || name == "git" && ["blame", "diff", "grep", "log", "show"].contains(&first)
            || name == "grep"
                && words.iter().any(|word| word.starts_with('-') && word.contains(['r', 'R']));
        let is_ours = words.iter().all(|word| is_ours(&line.path(word)))
            && (!looks_around || is_ours(&line.path(".")));
        origin.files &= is_ours;
        origin.output &= is_ours || NAMES_ONLY.contains(&name.as_str());
    }
    origin
}

/// Whether a command only gets packages. Nobody has to read what it says when it worked.
pub fn installs(command: &str) -> bool {
    let Some(line) = Line::parse(command) else { return false };
    let mut programs = line.programs.iter();
    programs.all(|words| {
        let first = words.get(1).map_or("", String::as_str);
        INSTALLERS.iter().any(|(name, firsts)| *name == words[0] && firsts.contains(&first))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the workspace answers, without links.
    fn is_inside(path: &str) -> bool {
        !path.starts_with('/') && !path.contains("..") && path != ".env"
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
        ] {
            assert!(only_reads(command, is_inside), "{command}");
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
            assert!(!only_reads(command, is_inside), "{command}");
        }
    }

    #[test]
    fn well_known_commands_are_local() {
        for command in [
            "ls",
            "cd app && cargo test 2>&1 | tail -20",
            "npm test",
            "git status",
            "git log -5",
            "mkdir -p a/b",
            "echo hi > a.txt && cat a.txt",
            "rm *.o",
            "git commit -m 'a b'",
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
}
