//! How a path from an app or an agent becomes a full path. Everything that reaches a file goes
//! through [`Workspace::inside`], and so nothing leaves the folder: not with `..`, not with a
//! whole path, and not through a symbolic link. [`Workspace::resolve`] also keeps the trash out of
//! reach.

use std::path::{Component, Path, PathBuf};

use os_core::{OsError, to_translate, tr, tr_with};

use super::{TRASH, Workspace, names};

/// For Windows, where the words of a model or a habit of a person can differ from this.
const HINT: &str =
    to_translate("Write it from the workspace and with `/`, such as `notes/ideas.txt`");

impl Workspace {
    /// The full path of something in the workspace or the trash, which may not exist yet.
    pub(crate) fn inside(&self, path: &str) -> Result<PathBuf, OsError> {
        let outside = || OsError::Denied(format!("`{path}` is outside the workspace"));
        if cfg!(windows) && !names::are_ordinary(path) {
            return Err(OsError::Denied(format!(
                "{} {}",
                tr_with("`{path}` is not a path that works here.", &[("path", &path)]),
                tr(HINT)
            )));
        }
        let mut inner = PathBuf::new();
        for part in Path::new(path).components() {
            match part {
                Component::Normal(name) => inner.push(name),
                Component::CurDir => {}
                _ => return Err(outside()),
            }
        }
        let (folder, inner) = match inner.strip_prefix(TRASH) {
            Ok(inner) => (&self.trash, inner),
            Err(_) => (&self.root, &*inner),
        };
        let full = folder.join(inner);
        match deepest_real_path(&full) {
            Some(real) if real.starts_with(folder) => Ok(full),
            _ => Err(outside()),
        }
    }

    /// Like [`Workspace::inside`], but the trash is out of reach too.
    pub(crate) fn resolve(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.inside(path)?;
        let in_trash = || OsError::Denied(tr_with("`{path}` is in the bin", &[("path", &path)]));
        if full.starts_with(&self.trash) {
            return Err(in_trash());
        }
        let real = deepest_real_path(&full);
        for candidate in [Some(&full), real.as_ref()].into_iter().flatten() {
            let first = candidate.strip_prefix(&self.root).ok().and_then(|p| p.iter().next());
            if first.is_some_and(|name| is_trash(&name.to_string_lossy())) {
                return Err(in_trash());
            }
        }
        Ok(full)
    }

    /// Models like to write the whole path of a file. The same path, from the workspace.
    pub fn from_root<'a>(&self, path: &'a str) -> &'a str {
        let rest = self.root.to_str().and_then(|root| path.strip_prefix(root));
        match rest.map(|rest| rest.strip_prefix('/').unwrap_or(rest)) {
            Some("") => ".",
            // `/home/dani-2` is not in `/home/dani`.
            Some(rest) if path.len() - rest.len() > self.root.as_os_str().len() => rest,
            _ => path,
        }
    }

    /// Where something really is after following links, from the workspace. `None` for what is out of
    /// reach.
    pub fn real(&self, path: &str) -> Option<String> {
        let full = self.resolve(path).ok()?;
        let exists = full.ancestors().find(|part| is_present(part))?;
        let real = deepest_real_path(&full)?.join(full.strip_prefix(exists).ok()?);
        Some(names::with_slashes(real.strip_prefix(&self.root).ok()?))
    }
}

/// Where `path` really is after following links, looking at the deepest part that exists.
/// `None` when a link points nowhere, because writing to it would create its target.
fn deepest_real_path(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|part| is_present(part))?.canonicalize().ok().map(names::plain)
}

/// Unlike `Path::exists`, this is also true for a link that points nowhere.
pub(crate) fn is_present(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Some file systems ignore case, so `.Trash` is the same folder there.
pub(in crate::effects) fn is_trash(name: &str) -> bool {
    name.eq_ignore_ascii_case(TRASH)
}
