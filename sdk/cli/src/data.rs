// Copied by sdk/generator from sdk/generator/templates/cli/src/data.rs: edit the template.

//! `-d` / `--data`, as Stripe's: `key=value`, nested keys `a[b]=c`, array items `a[]=x` or `a[0][b]=y`; plus
//! `key:=<JSON>` for a typed value (`isPrimary:=true`, `name:=null`) and `@file.json` / `@-` (stdin) for a whole
//! JSON body. In a body, a value is typed after the operation's schema when it knows the member (`isPrimary=true`
//! is a boolean, `unitPrice[amount]=0.45` stays the decimal string the API wants); otherwise it is a string.

use std::io::Read;

use serde_json::{Map, Number, Value};

use crate::invoke::{Kind, Member};

/// One `-d` argument.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// `@file.json`, `@-`: a whole JSON body.
    Whole(Value),
    /// `key=value` or `key:=json`.
    Pair { path: Vec<Seg>, value: Raw, key: String },
}

/// A step of a key: `a`, `[b]`, `[0]`, `[]`.
#[derive(Debug, Clone, PartialEq)]
pub enum Seg {
    Key(String),
    Index(usize),
    Push,
}

/// The value of a pair: text to type after the schema, or JSON as given (`:=`).
#[derive(Debug, Clone, PartialEq)]
pub enum Raw {
    Text(String),
    Json(Value),
}

/// Parses one `-d` argument (`@-` reads stdin).
pub fn parse(item: &str) -> Result<Item, String> {
    if item == "-" || item.starts_with('@') {
        let source = if item == "-" { "-" } else { &item[1..] };
        let text = if source == "-" {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map_err(|e| format!("-d @-: {e}"))?;
            text
        } else {
            std::fs::read_to_string(source).map_err(|e| format!("-d {item}: {e}"))?
        };
        let value: Value = serde_json::from_str(&text).map_err(|e| format!("-d {item}: not JSON: {e}"))?;
        if !value.is_object() {
            return Err(format!("-d {item}: a JSON object is expected"));
        }
        return Ok(Item::Whole(value));
    }
    let eq = item.find('=').ok_or_else(|| format!("-d {item}: expected key=value (or key:=json, @file.json)"))?;
    let (key, value, json) = if eq > 0 && item.as_bytes()[eq - 1] == b':' {
        (&item[..eq - 1], &item[eq + 1..], true)
    } else {
        (&item[..eq], &item[eq + 1..], false)
    };
    let path = parse_key(key).ok_or_else(|| format!("-d {item}: a key is name, name[key], name[0] or name[]"))?;
    let value = if json {
        Raw::Json(serde_json::from_str(value).map_err(|e| format!("-d {item}: not JSON after := ({e})"))?)
    } else {
        Raw::Text(value.to_string())
    };
    Ok(Item::Pair { path, value, key: key.to_string() })
}

fn parse_key(key: &str) -> Option<Vec<Seg>> {
    let (name, mut rest) = match key.find('[') {
        Some(i) => (&key[..i], &key[i..]),
        None => (key, ""),
    };
    if name.is_empty() {
        return None;
    }
    let mut path = vec![Seg::Key(name.to_string())];
    while !rest.is_empty() {
        let close = rest.find(']')?;
        if !rest.starts_with('[') {
            return None;
        }
        let inner = &rest[1..close];
        path.push(if inner.is_empty() {
            Seg::Push
        } else if let Ok(i) = inner.parse::<usize>() {
            Seg::Index(i)
        } else {
            Seg::Key(inner.to_string())
        });
        rest = &rest[close + 1..];
    }
    Some(path)
}

/// The kind of what a path reaches in a body, when the schema knows it.
fn kind_at<'a>(members: Option<&'a [Member]>, path: &[Seg]) -> Option<&'a Kind> {
    let mut kind: Option<&Kind> = None;
    let mut current = members;
    for (i, seg) in path.iter().enumerate() {
        let next = match (seg, i) {
            (Seg::Key(k), 0) => current?.iter().find(|m| m.name == k).map(|m| &m.kind),
            (Seg::Key(k), _) => match kind? {
                Kind::Object(ms) => ms.iter().find(|m| m.name == k).map(|m| &m.kind),
                Kind::Map(inner) => Some(*inner),
                _ => None,
            },
            (Seg::Index(_) | Seg::Push, _) => match kind? {
                Kind::Array(inner) => Some(*inner),
                _ => None,
            },
        };
        kind = Some(next?);
        current = None;
    }
    kind
}

fn coerce(text: &str, kind: Option<&Kind>, key: &str) -> Result<Value, String> {
    match kind {
        Some(Kind::Integer) => text
            .parse::<i64>()
            .map(Value::from)
            .map_err(|_| format!("-d {key}={text}: an integer is expected")),
        Some(Kind::Number) => text
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| format!("-d {key}={text}: a number is expected")),
        Some(Kind::Boolean) => match text {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(format!("-d {key}={text}: true or false is expected")),
        },
        _ => Ok(Value::String(text.to_string())),
    }
}

fn insert(target: &mut Value, path: &[Seg], value: Value, key: &str) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        *target = value;
        return Ok(());
    };
    let conflict = || format!("-d {key}: conflicts with another -d");
    match first {
        Seg::Key(k) => {
            if target.is_null() {
                *target = Value::Object(Map::new());
            }
            let object = target.as_object_mut().ok_or_else(conflict)?;
            insert(object.entry(k.clone()).or_insert(Value::Null), rest, value, key)
        }
        Seg::Index(i) => {
            if target.is_null() {
                *target = Value::Array(Vec::new());
            }
            let array = target.as_array_mut().ok_or_else(conflict)?;
            while array.len() <= *i {
                array.push(Value::Null);
            }
            insert(&mut array[*i], rest, value, key)
        }
        Seg::Push => {
            if target.is_null() {
                *target = Value::Array(Vec::new());
            }
            let array = target.as_array_mut().ok_or_else(conflict)?;
            array.push(Value::Null);
            let last = array.len() - 1;
            insert(&mut array[last], rest, value, key)
        }
    }
}

/// Applies `-d` items to a JSON body: whole bodies first (merged in order), then the pairs.
pub fn apply_body(items: &[Item], body: &mut Map<String, Value>, schema: Option<&[Member]>) -> Result<(), String> {
    let mut whole = Map::new();
    for item in items {
        if let Item::Whole(Value::Object(object)) = item {
            whole.extend(object.clone());
        }
    }
    // The typed flags win over a whole body, the pairs over both.
    let flags = std::mem::take(body);
    whole.extend(flags);
    let mut root = Value::Object(whole);
    for item in items {
        if let Item::Pair { path, value, key } = item {
            let value = match value {
                Raw::Json(v) => v.clone(),
                Raw::Text(text) => coerce(text, kind_at(schema, path), key)?,
            };
            insert(&mut root, path, value, key)?;
        }
    }
    if let Value::Object(object) = root {
        *body = object;
    }
    Ok(())
}

/// Applies `-d` items to a query (`GET`, `DELETE`): `key=value` pairs, `key[]=value` repeated; a whole JSON body
/// gives its members.
pub fn apply_query(items: &[Item], query: &mut Vec<(String, String)>) -> Result<(), String> {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    for item in items {
        match item {
            Item::Whole(Value::Object(object)) => {
                for (k, v) in object {
                    match v {
                        Value::Array(values) => query.extend(values.iter().map(|x| (k.clone(), text(x)))),
                        other => query.push((k.clone(), text(other))),
                    }
                }
            }
            Item::Whole(_) => {}
            Item::Pair { path, value, key } => {
                let name = match path.as_slice() {
                    [Seg::Key(name)] | [Seg::Key(name), Seg::Push] => name.clone(),
                    _ => return Err(format!("-d {key}: a query parameter is name=value or name[]=value")),
                };
                let value = match value {
                    Raw::Text(t) => t.clone(),
                    Raw::Json(v) => text(v),
                };
                query.push((name, value));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MONEY: &[Member] = &[
        Member { name: "amount", kind: Kind::String, required: true },
        Member { name: "currency", kind: Kind::String, required: true },
    ];
    const BODY: &[Member] = &[
        Member { name: "name", kind: Kind::String, required: true },
        Member { name: "unitPrice", kind: Kind::Object(MONEY), required: false },
        Member { name: "isPrimary", kind: Kind::Boolean, required: false },
        Member { name: "count", kind: Kind::Integer, required: false },
        Member { name: "tags", kind: Kind::Array(&Kind::String), required: false },
        Member { name: "lines", kind: Kind::Array(&Kind::Object(MONEY)), required: false },
    ];

    fn body(items: &[&str]) -> Result<Value, String> {
        let items: Vec<Item> = items.iter().map(|i| parse(i)).collect::<Result<_, _>>()?;
        let mut body = Map::new();
        apply_body(&items, &mut body, Some(BODY))?;
        Ok(Value::Object(body))
    }

    #[test]
    fn nesting_arrays_and_types() {
        assert_eq!(
            body(&["name=Œufs", "unitPrice[amount]=0.45", "unitPrice[currency]=EUR", "isPrimary=true", "count=3",
                   "tags[]=a", "tags[]=b", "lines[0][amount]=1", "lines[1][amount]=2", "extra[deep][x]=1"]).unwrap(),
            json!({
                "name": "Œufs", "unitPrice": {"amount": "0.45", "currency": "EUR"}, "isPrimary": true, "count": 3,
                "tags": ["a", "b"], "lines": [{"amount": "1"}, {"amount": "2"}], "extra": {"deep": {"x": "1"}}
            })
        );
    }

    #[test]
    fn json_values_and_errors() {
        assert_eq!(body(&["name:=null", "isPrimary:=false"]).unwrap(), json!({"name": null, "isPrimary": false}));
        assert!(body(&["isPrimary=yes"]).unwrap_err().contains("true or false"));
        assert!(body(&["count=x"]).unwrap_err().contains("integer"));
        assert!(body(&["name"]).is_err());
        assert!(body(&["name=a", "name[x]=b"]).unwrap_err().contains("conflicts"));
        assert!(parse("[x]=1").is_err());
    }

    #[test]
    fn query_pairs() {
        let items: Vec<Item> = ["status=ACTIVE", "tag[]=a", "tag[]=b"].iter().map(|i| parse(i).unwrap()).collect();
        let mut query = Vec::new();
        apply_query(&items, &mut query).unwrap();
        assert_eq!(query, [("status".into(), "ACTIVE".into()), ("tag".into(), "a".into()), ("tag".into(), "b".into())]);
    }
}
