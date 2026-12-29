use dekopon_provider_sdk::provider::Response;
use roxmltree::{Document, Node};
use serde_json::{Map, Value, map::Entry, value::RawValue};

use super::Error;

const MAX_BYTES: usize = 1024 * 1024;

pub fn json(response: Response) -> Result<Vec<u8>, Error> {
    let body = response.body.trim_ascii();
    if !(200..300).contains(&response.status)
        || header(&response, &["x-amz-function-error"]).is_some()
    {
        let value = match body.first() {
            Some(b'<') => xml(body),
            Some(b'{') => serde_json::from_slice(body).map_err(Error::Json),
            _ => Ok(Value::Null),
        };
        return Err(aws_error(&response, value));
    }
    let mut answer = match body.first() {
        None => b"null".to_vec(),
        Some(b'<') => {
            let value = xml(body)?;
            if value.get("Error").is_some() {
                return Err(aws_error(&response, Ok(value)));
            }
            serde_json::to_vec(&value)?
        }
        Some(_) if body.len() > MAX_BYTES => return Err(Error::TooLarge),
        Some(_) => {
            serde_json::from_slice::<&RawValue>(body)?;
            body.to_vec()
        }
    };
    if answer.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    if answer.len() < MAX_BYTES {
        answer.push(b'\n');
    }
    Ok(answer)
}

fn xml(body: &[u8]) -> Result<Value, Error> {
    let doc = Document::parse(std::str::from_utf8(body)?)?;
    element(doc.root(), 0)
}

fn element(node: Node<'_, '_>, depth: usize) -> Result<Value, Error> {
    if depth > 128 {
        return Err(Error::Depth);
    }
    let mut fields = Map::new();
    for child in node.children().filter(Node::is_element) {
        let name = child.tag_name().name();
        let value = element(child, depth + 1)?;
        match fields.entry(name) {
            Entry::Vacant(slot) => {
                slot.insert(if matches!(name, "member" | "item") {
                    Value::Array(vec![value])
                } else {
                    value
                });
            }
            Entry::Occupied(mut slot) => match slot.get_mut() {
                Value::Array(list) => list.push(value),
                first => *first = Value::Array(vec![first.take(), value]),
            },
        }
    }
    if fields.is_empty() {
        Ok(Value::String(
            node.children()
                .filter(Node::is_text)
                .filter_map(|n| n.text())
                .collect(),
        ))
    } else {
        Ok(Value::Object(fields))
    }
}

fn header<'a>(response: &'a Response, names: &[&str]) -> Option<std::borrow::Cow<'a, str>> {
    response
        .headers
        .iter()
        .find(|h| names.iter().any(|name| h.name.eq_ignore_ascii_case(name)))
        .map(|h| String::from_utf8_lossy(&h.value))
}

fn aws_error(response: &Response, parsed: Result<Value, Error>) -> Error {
    let mut details = String::new();
    let value = parsed.unwrap_or_else(|error| {
        details = format!(" {error}");
        Value::Null
    });
    let envelope = value
        .get("ErrorResponse")
        .or_else(|| value.get("Response"))
        .unwrap_or(&value);
    let error = envelope
        .pointer("/Errors/Error")
        .or_else(|| envelope.get("Error"))
        .unwrap_or(envelope);
    let field = |names: &[&str]| {
        [error, envelope, &value]
            .into_iter()
            .find_map(|object| names.iter().find_map(|key| object.get(key)?.as_str()))
    };
    let kind = header(response, &["x-amzn-errortype", "x-amz-function-error"]);
    let id = header(
        response,
        &["x-amzn-requestid", "x-amzn-request-id", "x-amz-request-id"],
    );
    if let Some(code) = field(&["Code", "code", "__type", "errorType"]).or(kind.as_deref()) {
        details.push(' ');
        details.push_str(code.rsplit('#').next().unwrap_or(code));
    }
    if let Some(message) = field(&["Message", "message", "errorMessage"]) {
        details.push_str(": ");
        details.push_str(message);
    }
    if let Some(request) =
        field(&["RequestId", "RequestID", "requestId", "requestID"]).or(id.as_deref())
    {
        details.push_str(" (request ");
        details.push_str(request);
        details.push(')');
    }
    Error::Aws {
        status: response.status,
        details,
    }
}
