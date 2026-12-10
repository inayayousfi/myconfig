//! One key of a JSON object file under the home directory, whose value is held as JSON
//! text. A key may name a nested key with dots, as in `helium.browser.zen_mode`. The
//! other keys of the file stay as they are.
use std::path::PathBuf;

use serde_json::{Map, Value};

use super::Kind;
use crate::{Context, ModuleResult};

pub(super) struct JsonKey<'a> {
    /// The file, relative to the home directory.
    pub file: &'a str,
    pub key: &'a str,
}

impl JsonKey<'_> {
    fn path(&self, ctx: &Context) -> PathBuf {
        ctx.home.join(self.file)
    }

    /// The file's object, empty when the file is missing.
    fn object(&self, ctx: &Context) -> ModuleResult<Map<String, Value>> {
        let path = self.path(ctx);
        let Ok(text) = std::fs::read(&path) else {
            return Ok(Map::new());
        };
        match serde_json::from_slice(&text)? {
            Value::Object(object) => Ok(object),
            _ => Err(format!("{} does not hold a JSON object", path.display()).into()),
        }
    }

    fn save(&self, ctx: &Context, object: Map<String, Value>) -> ModuleResult {
        let path = self.path(ctx);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec(&Value::Object(object))?)?;
        Ok(())
    }

    /// The names that lead to the key, the last one holding the value.
    fn names(&self) -> Vec<&str> {
        self.key.split('.').collect()
    }
}

impl Kind for JsonKey<'_> {
    fn describe(&self) -> String {
        format!("{} in ~/{}", self.key, self.file)
    }

    fn read(&self, ctx: &Context) -> ModuleResult<Option<String>> {
        let mut current = Value::Object(self.object(ctx)?);
        for name in self.names() {
            let Value::Object(object) = current else {
                return Ok(None);
            };
            let Some(value) = object.get(name) else {
                return Ok(None);
            };
            current = value.clone();
        }
        Ok(Some(current.to_string()))
    }

    fn write(&self, ctx: &Context, value: &str) -> ModuleResult {
        let mut object = self.object(ctx)?;
        let value: Value = serde_json::from_str(value)?;
        let names = self.names();
        let (name, parents) = names
            .split_last()
            .ok_or_else(|| format!("{} names no key", self.describe()))?;
        let mut current = &mut object;
        for parent in parents {
            let child = current
                .entry((*parent).to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            if !child.is_object() {
                *child = Value::Object(Map::new());
            }
            current = child
                .as_object_mut()
                .expect("a JSON object was just put there");
        }
        current.insert((*name).to_owned(), value);
        self.save(ctx, object)
    }

    fn delete(&self, ctx: &Context) -> ModuleResult {
        let mut object = self.object(ctx)?;
        let names = self.names();
        let Some((name, parents)) = names.split_last() else {
            return Ok(());
        };
        let mut current = &mut object;
        for parent in parents {
            match current.get_mut(*parent) {
                Some(Value::Object(child)) => current = child,
                _ => return Ok(()),
            }
        }
        if current.remove(*name).is_some() {
            self.save(ctx, object)?;
        }
        Ok(())
    }
}
