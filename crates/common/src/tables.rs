use crate::files;
use std::io::ErrorKind;
use std::path::Path;
use toml_edit::{DocumentMut, Item, Table, TableLike, TomlError};

pub fn read(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

pub fn put(document: &mut DocumentMut, id: &str, item: Option<Item>) -> Result<(), String> {
    let (name, key) = id.split_once('.').unwrap_or(("", id));
    let table: &mut dyn TableLike = if name.is_empty() {
        document.as_table_mut()
    } else {
        if item.is_none() && !document.contains_key(name) {
            return Ok(());
        }
        document
            .entry(name)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or_else(|| format!("{name} is not a table"))?
    };
    let Some(mut item) = item else {
        table.remove(key);
        return Ok(());
    };
    let old = table.get(key).and_then(Item::as_value);
    if let (Some(old), Some(new)) = (old, item.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    match table.get_mut(key) {
        Some(place) => *place = item,
        None => {
            table.insert(key, item);
        }
    }
    Ok(())
}

pub fn change<'a>(
    file: &Path,
    changes: impl IntoIterator<Item = (&'a str, Option<Item>)>,
) -> Result<(), String> {
    let old = read(file)?;
    let wrong = |error: String| format!("{}: {}", file.display(), error.trim());
    let mut document: DocumentMut = old
        .parse()
        .map_err(|error: TomlError| wrong(error.to_string()))?;
    for (id, item) in changes {
        put(&mut document, id, item).map_err(wrong)?;
    }
    let new = document.to_string();
    if new == old {
        return Ok(());
    }
    files::replace(file, &new).map_err(|error| wrong(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use toml_edit::value;

    #[test]
    fn a_value_is_changed_and_the_rest_stays() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.toml");
        let before = "# mine\ntheme = \"a\"\n\n[font]\nfamily = \"Old\" # here\nsize = 11.0\n";
        std::fs::write(&file, before).unwrap();
        let changes = [
            ("font.family", Some(value("New"))),
            ("theme", None),
            ("cursor.blink", Some(value(false))),
            ("window.blur", None),
        ];
        change(&file, changes).unwrap();
        let after = std::fs::read_to_string(&file).unwrap();
        assert!(after.contains("family = \"New\" # here\nsize = 11.0\n"));
        assert!(after.contains("[cursor]\nblink = false\n"));
        assert!(!after.contains("theme") && !after.contains("window"));
    }

    #[test]
    fn a_table_in_one_line_is_changed() {
        let mut document: DocumentMut = "font = { size = 9 }\n".parse().unwrap();
        put(&mut document, "font.family", Some(value("A"))).unwrap();
        let text = document.to_string();
        assert!(text.starts_with("font = {") && text.contains("family = \"A\""));
        assert!(put(&mut document, "font.size", None).is_ok());
        assert!(!document.to_string().contains("size"));
    }

    #[test]
    fn a_new_file_is_made_and_a_broken_one_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("new/a.toml");
        change(&file, [("a", None)]).unwrap();
        assert!(!file.exists());
        change(&file, [("a.b", Some(value(1)))]).unwrap();
        assert_eq!(read(&file).unwrap(), "[a]\nb = 1\n");
        std::fs::write(&file, "a = \n").unwrap();
        assert!(change(&file, [("b", Some(value(1)))]).is_err());
        std::fs::write(&file, "a = 1\n").unwrap();
        assert!(change(&file, [("a.b", Some(value(1)))]).is_err());
        assert_eq!(read(&file).unwrap(), "a = 1\n");
    }
}
