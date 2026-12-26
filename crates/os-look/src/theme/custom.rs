//! Themes that people write themselves. A file names a theme that it is like, and what is different.

use std::borrow::Borrow;

use serde_json::Value;

use super::Theme;

/// Reads a theme such as `{ "id": "mint", "name": "Mint", "like": "shadcn", "accent": "#0f766e" }`.
/// Every field of [`Theme`] can be there, and of a box only the parts that change.
pub fn from_json<T: Borrow<Theme>>(text: &str, known: &[T]) -> Result<Theme, String> {
    let mut changes: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let fields = changes.as_object_mut().ok_or("a theme is an object")?;
    let like = fields.remove("like").ok_or("the field \"like\" is missing")?;
    let base = known.iter().map(Borrow::borrow).find(|theme| theme.id.as_str() == like);
    let base = base.ok_or_else(|| format!("there is no theme {like}"))?;
    if !fields.contains_key("id") || !fields.contains_key("name") {
        return Err("a theme needs an \"id\" and a \"name\"".into());
    }
    let mut theme = serde_json::to_value(base).map_err(|error| error.to_string())?;
    change(&mut theme, changes, "")?;
    serde_json::from_value(theme).map_err(|error| error.to_string())
}

fn change(old: &mut Value, new: Value, path: &str) -> Result<(), String> {
    let (Value::Object(old), Value::Object(new)) = (&mut *old, &new) else {
        *old = new;
        return Ok(());
    };
    // `{ "solid": "#fff" }` instead of `{ "down": [...] }` is another kind of fill, not a part.
    let is_fill = old.len() == 1;
    for (name, new) in new {
        match old.get_mut(name) {
            Some(old) => change(old, new.clone(), &format!("{path}{name}."))?,
            None if is_fill => {
                old.clear();
                old.insert(name.clone(), new.clone());
            }
            None => return Err(format!("there is no field {path}{name}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::{Fill, hex};
    use crate::theme::all;

    fn read(text: &str) -> Result<Theme, String> {
        from_json(text, &all())
    }

    #[test]
    fn a_file_says_only_what_is_different() {
        let mint = read(
            r##"{ "id": "mint", "name": "Mint", "like": "winxp", "accent": "#0f766e",
                  "bar": { "fill": { "solid": "#0f766e80" } }, "pad": 20 }"##,
        );
        let mint = mint.unwrap();
        let like = all().into_iter().find(|theme| theme.id == "winxp").unwrap();
        assert_eq!((mint.accent, mint.pad), (hex(0x0f766e), 20.0));
        assert!(matches!(mint.bar.fill, Fill::Solid(color) if color.3 == 0x80));
        assert_eq!((mint.bar.ink, mint.window), (like.bar.ink, like.window));
    }

    #[test]
    fn mistakes_are_explained() {
        let problem = |fields: &str| {
            read(&format!(r#"{{ "id": "x", "name": "X", "like": "kde" {fields} }}"#)).unwrap_err()
        };
        assert_eq!(problem(r#", "bar": { "colour": 1 }"#), "there is no field bar.colour");
        assert!(problem(r#", "accent": "red""#).contains("red is not a color like #ff8060"));
        assert_eq!(read("[]").unwrap_err(), "a theme is an object");
        assert!(read(r#"{ "like": "dos" }"#).unwrap_err().contains("no theme \"dos\""));
    }
}
