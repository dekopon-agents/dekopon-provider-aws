use std::collections::BTreeMap;

use serde::Deserializer;
use serde::de::{MapAccess, Visitor};
use serde_json::value::RawValue;

use super::{Error, Service};

enum Model {
    Named(&'static [(&'static str, Exposure)]),
    Rest(&'static [Route]),
}

enum Exposure {
    Safe,
    Secret,
    Stream,
    QueryFlag(&'static str),
    Conditional(Condition, &'static str),
}

enum Condition {
    Require(&'static str),
    Forbid(&'static str),
    ClientSecret,
    TestState,
}

use Condition::*;
use Exposure::*;

enum Parameter {
    Optional(&'static str),
    Required(&'static str),
    Repeated(&'static str),
    StringMap,
}

use Parameter::*;

struct Route {
    method: &'static str,
    uri: &'static str,
    query: &'static [Parameter],
    exposure: Exposure,
}

const fn route(
    method: &'static str,
    uri: &'static str,
    query: &'static [Parameter],
    exposure: Exposure,
) -> Route {
    Route {
        method,
        uri,
        query,
        exposure,
    }
}

include!("catalog.rs");

pub(super) fn named(service: &str, operation: &str, body: Option<&str>) -> Result<(), Error> {
    let model = MODELS
        .iter()
        .find(|(name, _)| *name == service)
        .ok_or(Error::Unresolved)?;
    let operations = match model.1 {
        Model::Named(operations) => operations,
        Model::Rest(_) => return Err(Error::Unresolved),
    };
    let Ok(index) = operations.binary_search_by_key(&operation, |(name, _)| name) else {
        return Err(Error::Unresolved);
    };
    let fields = body.map(object).transpose()?;
    match &operations[index].1 {
        Secret => Err(Error::Credentials),
        Stream => Err(Error::Stream),
        QueryFlag(_) => Err(Error::Unresolved),
        Safe => Ok(()),
        Conditional(condition, members) => {
            condition.check(&fields.ok_or(Error::Unresolved)?, members)
        }
    }
}

impl Condition {
    fn check(&self, fields: &BTreeMap<String, &RawValue>, members: &str) -> Result<(), Error> {
        if fields
            .keys()
            .any(|key| !members.split_ascii_whitespace().any(|m| m == key))
        {
            return Err(Error::Unresolved);
        }
        let flag = |name: &str| match fields.get(name).map(|v| v.get()) {
            Some("true") => Ok(true),
            None | Some("false") => Ok(false),
            Some(_) => Err(Error::Unresolved),
        };
        let exposes = match self {
            Require(key) => !flag(key)?,
            Forbid(key) => flag(key)?,
            ClientSecret => {
                fields.contains_key("ClientSecret")
                    || (flag("GenerateSecret")? && !flag("PublishSecretsInAWSSecretsManager")?)
            }
            TestState => {
                // A task can return an AWS reply as output even with revealSecrets off.
                flag("revealSecrets")? || !local_state(fields)?
            }
        };
        if exposes {
            return Err(Error::Credentials);
        }
        Ok(())
    }
}

fn string(fields: &BTreeMap<String, &RawValue>, key: &str) -> Result<String, Error> {
    let value = fields.get(key).ok_or(Error::Unresolved)?.get();
    if !value.starts_with('"') {
        return Err(Error::Unresolved);
    }
    serde_json::from_str(value).map_err(Error::InputJson)
}

fn local_state(fields: &BTreeMap<String, &RawValue>) -> Result<bool, Error> {
    let definition = string(fields, "definition")?;
    let mut state = object(&definition)?;
    if fields.contains_key("stateName") {
        let name = string(fields, "stateName")?;
        let states = object(state.get("States").ok_or(Error::Unresolved)?.get())?;
        state = object(states.get(&name).ok_or(Error::Unresolved)?.get())?;
    }
    Ok(matches!(
        string(&state, "Type")?.as_str(),
        "Pass" | "Choice" | "Wait" | "Succeed" | "Fail"
    ))
}

pub(super) fn object(body: &str) -> Result<BTreeMap<String, &RawValue>, Error> {
    if !body.trim_start().starts_with('{') {
        return Err(Error::Object);
    }
    let mut json = serde_json::Deserializer::from_str(body);
    let fields = json.deserialize_map(Fields).map_err(Error::InputJson)?;
    json.end().map_err(Error::InputJson)?;
    Ok(fields)
}

// AWS receives the original bytes, so a last-wins JSON map cannot decide which flag it sees.
struct Fields;

impl<'de> Visitor<'de> for Fields {
    type Value = BTreeMap<String, &'de RawValue>;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("one JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut fields = BTreeMap::new();
        while let Some((key, value)) = map.next_entry()? {
            if fields.insert(key, value).is_some() {
                return Err(serde::de::Error::custom("use each AWS field once"));
            }
        }
        Ok(fields)
    }
}

fn split_uri(uri: &str) -> (&str, &str) {
    uri.split_once('?').unwrap_or((uri, ""))
}

fn pair(field: &str) -> (&str, &str) {
    field.split_once('=').unwrap_or((field, ""))
}

pub(super) fn field_name(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn matches_path(template: &str, path: &str) -> bool {
    let mut segments = path.split('/');
    for label in template.split('/') {
        let Some(segment) = segments.next() else {
            return false;
        };
        if label.starts_with('{') {
            if segment.is_empty() {
                return false;
            }
            if label.ends_with("+}") {
                return true;
            }
        } else if label != segment {
            return false;
        }
    }
    segments.next().is_none()
}

type Query<'a> = BTreeMap<&'a str, Vec<&'a str>>;

impl Route {
    fn accepts_query(&self, query: &Query<'_>) -> bool {
        let (_, fixed) = split_uri(self.uri);
        let selectors = || fixed.split_terminator('&').map(pair);
        self.query.iter().all(|arg| match arg {
            Required(key) => {
                matches!(query.get(key).map(Vec::as_slice), Some([value]) if !value.is_empty())
            }
            Optional(_) | Repeated(_) | StringMap => true,
        }) && selectors().all(|(k, v)| query.get(k).is_some_and(|values| values == &[v]))
            && query.iter().all(|(key, values)| {
                selectors().any(|(k, _)| k == *key)
                    || self.query.iter().any(|arg| match arg {
                        Required(name) | Optional(name) => name == key && values.len() == 1,
                        Repeated(name) => name == key,
                        StringMap => field_name(key) && values.len() == 1,
                    })
            })
    }
}

pub(super) fn rest(
    service: &Service,
    method: &str,
    uri: &str,
    body: &[String],
) -> Result<(), Error> {
    let (path, fields) = split_uri(uri);
    if path.contains("//")
        || path.split('/').any(|s| matches!(s, "." | ".."))
        || path.split('%').skip(1).any(|s| !s.starts_with("20"))
        || path.contains([';', ' '])
        || fields.contains(';')
    {
        return Err(Error::Path);
    }
    let mut query = Query::new();
    for field in fields.split_terminator('&') {
        let (key, value) = pair(field);
        query.entry(key).or_default().push(value);
    }

    let routes = MODELS
        .iter()
        .flat_map(|(name, model)| match model {
            Model::Rest(routes) if service.shares_endpoint(name) => *routes,
            Model::Rest(_) | Model::Named(_) => &[],
        })
        .filter(|route| route.method == method);
    // AWS routes a literal path such as /automationrulesv2/list before a resource label.
    let literal = routes.clone().any(|route| split_uri(route.uri).0 == path);
    let mut matches = routes.filter(|route| {
        let template = split_uri(route.uri).0;
        (if literal {
            template == path
        } else {
            matches_path(template, path)
        }) && route.accepts_query(&query)
    });
    let route = matches.next().ok_or(Error::Unresolved)?;
    if matches.next().is_some() {
        return Err(Error::Unresolved);
    }
    match route.exposure {
        Safe => Ok(()),
        Secret => Err(Error::Credentials),
        Stream => Err(Error::Stream),
        Conditional(..) => Err(Error::Unresolved),
        QueryFlag(key) => match (body, query.get(key).map(Vec::as_slice)) {
            ([], None | Some(["false"])) => Ok(()),
            ([], Some(["true"])) => Err(Error::Credentials),
            _ => Err(Error::Unresolved),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Call, Format};

    #[test]
    fn every_catalog_entry_resolves_before_request_construction() {
        let mut count = 0;
        for &(name, ref model) in MODELS {
            let service = Service::find(name).unwrap();
            let mut probe = |operation: &str, parameters: Vec<String>, rule: &Exposure| {
                count += 1;
                let call = Call {
                    service: name.into(),
                    operation: operation.into(),
                    parameters,
                    region: Some("eu-central-1".into()),
                };
                let result = call.request();
                match rule {
                    Safe => assert!(result.is_ok(), "{name} {operation}: {result:?}"),
                    Stream => assert!(matches!(result, Err(Error::Stream))),
                    Secret | QueryFlag(_) | Conditional(..) => assert!(
                        matches!(result, Err(Error::Credentials)),
                        "{name} {operation}: {result:?}"
                    ),
                }
            };
            match model {
                Model::Named(entries) => {
                    for (operation, rule) in *entries {
                        let parameters = match service.format {
                            Format::Form(_) => vec![],
                            Format::Json(..) => vec![match rule {
                                Conditional(Forbid(key), _) => format!(r#"{{"{key}":true}}"#),
                                Conditional(ClientSecret, _) => r#"{"GenerateSecret":true}"#.into(),
                                Conditional(TestState, _) => r#"{"revealSecrets":true}"#.into(),
                                _ => "{}".into(),
                            }],
                            Format::RestJson | Format::RestXml => panic!("{name}"),
                        };
                        probe(operation, parameters, rule);
                    }
                }
                Model::Rest(routes) => {
                    for route in *routes {
                        let (path, fixed) = split_uri(route.uri);
                        let mut path = path
                            .split('/')
                            .map(|s| if s.starts_with('{') { "example" } else { s })
                            .collect::<Vec<_>>()
                            .join("/");
                        let mut fields: Vec<_> =
                            fixed.split_terminator('&').map(String::from).collect();
                        for param in route.query {
                            if let Required(key) = param {
                                fields.push(format!("{key}=example"));
                            }
                        }
                        if let QueryFlag(key) = route.exposure {
                            fields.push(format!("{key}=true"));
                        }
                        if !fields.is_empty() {
                            path.push('?');
                            path.push_str(&fields.join("&"));
                        }
                        probe(route.method, vec![path], &route.exposure);
                    }
                }
            }
        }
        assert_eq!(count, 6250);
    }
}
