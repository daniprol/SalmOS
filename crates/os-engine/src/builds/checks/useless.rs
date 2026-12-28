//! Finds functions of a patch that change nothing. A patch runs after the app, so it reaches only what is not
//! `local` there. Nothing crashes when it tries, and then an agent says that it repaired something.

/// What is wrong with each function of the patch that nobody calls.
pub fn useless_functions(source: &str, patch: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, is_local) in functions(patch) {
        if uses(patch, name) > 1 {
            continue;
        }
        let in_app = functions(source).find(|(it, _)| *it == name);
        let advice = match in_app {
            Some((_, true)) => format!(
                "The app's own `{name}` is local, so a patch can't replace it. Replace the functions that \
                 call it too, such as `view` or `update`"
            ),
            Some((_, false)) if is_local => {
                format!("To replace the app's own `{name}`, define it without `local`")
            }
            None if is_local => "Nothing in the patch calls it".into(),
            _ => continue,
        };
        problems.push(format!("the function `{name}` of the patch has no effect. {advice}"));
    }
    problems
}

/// The functions that begin at the start of a line, and whether each is local.
fn functions(code: &str) -> impl Iterator<Item = (&str, bool)> {
    code.lines().filter_map(|line| {
        let after_local = line.strip_prefix("local ");
        let rest = after_local.unwrap_or(line).strip_prefix("function ")?;
        let (name, _) = rest.split_once('(')?;
        Some((name.trim(), after_local.is_some()))
    })
}

/// How often a name is in the patch. `local old = total` only keeps the old function, and that calls nobody.
fn uses(patch: &str, name: &str) -> usize {
    let keeps = |line: &&str| line.starts_with("local ") && !line.contains(['(', '{']);
    patch.lines().filter(|line| !keeps(line)).flat_map(words).filter(|word| *word == name).count()
}

fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|letter: char| !letter.is_alphanumeric() && letter != '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_that_misses_the_app_says_how_to_reach_it() {
        let source = "local function total(m) end\nfunction row(m) end\nfunction view(m)\n  total(m) row(m)\nend";
        let problem = |patch: &str| useless_functions(source, patch).join("\n");
        assert!(
            problem("local function total(m) return 1 end").contains("a patch can't replace it")
        );
        assert!(problem("function total(m) return 1 end").contains("such as `view`"));
        let kept = "local old_total = total\nfunction total(m) return 1 end";
        assert!(problem(kept).contains("a patch can't replace it"));
        assert!(problem("local function row(m) end").contains("without `local`"));
        assert!(problem("local function other() end").contains("Nothing in the patch"));
        for good in [
            "function row(m) end",
            "function helper() end",
            "local old = view\nfunction view(m, default) return old(m, default) end",
            "local function total(m) end\nfunction view(m)\n  total(m)\nend",
        ] {
            assert_eq!(problem(good), "", "{good}");
        }
    }
}
