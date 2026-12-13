//! The XML-RPC external API that existing ERP client libraries speak, over
//! the door the product already has (spec 195).
//!
//! `/xmlrpc/2/common` answers `version` and `authenticate`. `/xmlrpc/2/object`
//! answers `execute_kw`. A call is an API key (`xl_…`) or it is refused; a
//! password is never looked up. `search_read`, `read`, `create`, `write` and
//! `unlink` are the registry's list, get, create, update and archive (or
//! delete when the module has no archive). The answer is that action's own
//! JSON, written back as XML-RPC. A refusal is the registry's own code.
//!
//! The codec is this file. A `<!` (a doctype, an entity, a comment, a CDATA
//! section) is refused before anything is expanded, and an entity is decoded
//! once into text and never read as markup again. A body past [`MOST_BYTES`]
//! is refused whole.

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::Registry;

use crate::http::Api;

/// The most a call may be. The route's body limit is the same number, so a
/// larger upload is refused by the server before this codec sees it.
pub const MOST_BYTES: usize = 1 << 20;

/// How deep a value may nest. Past this the document is a refusal, not a stack.
const MOST_DEPTH: usize = 32;

/// How many values and members one document may hold.
const MOST_NODES: usize = 10_000;

/// One XML-RPC value. A double keeps the digits the caller wrote, so a money
/// figure is never passed through a float.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Int(i64),
    Bool(bool),
    Str(String),
    Double(String),
    Date(String),
    Bytes(String),
    Array(Vec<Value>),
    Struct(Vec<(String, Value)>),
    Nil,
}

#[derive(Debug)]
struct Call {
    name: String,
    params: Vec<Value>,
}

struct Plan {
    calls: Vec<(String, serde_json::Value)>,
    /// More than one write or unlink answers `true` once they have all landed.
    many_are_true: bool,
}

fn bad() -> AppError {
    AppError::new("xmlrpc.bad_body")
}

fn too_large() -> AppError {
    AppError::new("xmlrpc.too_large")
}

fn call_error() -> AppError {
    AppError::new("xmlrpc.bad_call")
}

fn unknown(method: &str) -> AppError {
    AppError::new("xmlrpc.unknown_method").with("method", method)
}

struct Cur<'a> {
    s: &'a str,
    i: usize,
    nodes: usize,
}

impl<'a> Cur<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn starts(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if self.starts(prefix) {
            self.i += prefix.len();
            true
        } else {
            false
        }
    }

    fn require(&mut self, prefix: &str) -> Result<()> {
        if self.eat(prefix) { Ok(()) } else { Err(bad()) }
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.i += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn note(&mut self) -> Result<()> {
        self.nodes += 1;
        if self.nodes > MOST_NODES {
            Err(bad())
        } else {
            Ok(())
        }
    }

    fn name(&mut self) -> Result<String> {
        let start = self.i;
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-') {
                self.i += ch.len_utf8();
            } else {
                break;
            }
        }
        if self.i == start {
            return Err(bad());
        }
        Ok(self.s[start..self.i].to_string())
    }

    /// At a `<`. The name, and whether the tag was empty (`/>`).
    fn open(&mut self) -> Result<(String, bool)> {
        self.skip_ws();
        self.require("<")?;
        if self.starts("!") || self.starts("?") || self.starts("/") {
            return Err(bad());
        }
        let name = self.name()?;
        self.skip_ws();
        let empty = self.eat("/");
        self.skip_ws();
        self.require(">")?;
        Ok((name, empty))
    }

    fn close(&mut self, name: &str) -> Result<()> {
        self.skip_ws();
        self.require("</")?;
        self.require(name)?;
        self.skip_ws();
        self.require(">")?;
        Ok(())
    }

    fn text_until_tag(&mut self) -> Result<String> {
        let rest = self.rest();
        let Some(end) = rest.find('<') else {
            return Err(bad());
        };
        let raw = &rest[..end];
        self.i += end;
        decode_entities(raw)
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > MOST_DEPTH {
            return Err(bad());
        }
        self.note()?;
        let (tag, empty) = self.open()?;
        if tag != "value" {
            return Err(bad());
        }
        if empty {
            return Ok(Value::Str(String::new()));
        }
        self.skip_ws();
        let parsed = if self.starts("</value>") {
            Value::Str(String::new())
        } else if self.starts("<") {
            self.typed(depth)?
        } else {
            Value::Str(self.text_until_tag()?)
        };
        self.close("value")?;
        Ok(parsed)
    }

    fn typed(&mut self, depth: usize) -> Result<Value> {
        let (tag, empty) = self.open()?;
        if empty {
            return match tag.as_str() {
                "nil" => Ok(Value::Nil),
                "string" | "base64" | "dateTime.iso8601" => Ok(Value::Str(String::new())),
                "array" => Ok(Value::Array(Vec::new())),
                "struct" => Ok(Value::Struct(Vec::new())),
                _ => Err(bad()),
            };
        }
        let value = match tag.as_str() {
            "int" | "i4" | "i8" => Value::Int(self.whole()?),
            "boolean" => Value::Bool(self.bit()?),
            "string" => Value::Str(self.text_until_tag()?),
            "double" => Value::Double(self.plain_number()?),
            "dateTime.iso8601" => Value::Date(self.text_until_tag()?),
            "base64" => Value::Bytes(self.text_until_tag()?.trim().to_string()),
            "nil" => {
                self.skip_ws();
                if !self.starts("</") {
                    return Err(bad());
                }
                Value::Nil
            }
            "array" => self.array(depth)?,
            "struct" => self.structure(depth)?,
            _ => return Err(bad()),
        };
        self.close(&tag)?;
        Ok(value)
    }

    fn whole(&mut self) -> Result<i64> {
        let text = self.text_until_tag()?;
        let text = text.trim();
        if text.is_empty() {
            return Err(bad());
        }
        text.parse::<i64>().map_err(|_| bad())
    }

    fn bit(&mut self) -> Result<bool> {
        match self.text_until_tag()?.trim() {
            "1" => Ok(true),
            "0" => Ok(false),
            _ => Err(bad()),
        }
    }

    /// The caller's digits, kept as text. A double is not money: nothing here
    /// adds it, and `10.50` stays `10.50`.
    fn plain_number(&mut self) -> Result<String> {
        let text = self.text_until_tag()?;
        let text = text.trim();
        if !decimal_text(text) {
            return Err(bad());
        }
        Ok(text.to_string())
    }

    fn array(&mut self, depth: usize) -> Result<Value> {
        self.skip_ws();
        if self.starts("</array>") {
            return Ok(Value::Array(Vec::new()));
        }
        let (tag, empty) = self.open()?;
        if tag != "data" {
            return Err(bad());
        }
        let mut items = Vec::new();
        if !empty {
            loop {
                self.skip_ws();
                if self.starts("</") {
                    break;
                }
                items.push(self.value(depth + 1)?);
            }
            self.close("data")?;
        }
        Ok(Value::Array(items))
    }

    fn structure(&mut self, depth: usize) -> Result<Value> {
        let mut members = Vec::new();
        loop {
            self.skip_ws();
            if self.starts("</") {
                break;
            }
            self.note()?;
            let (tag, empty) = self.open()?;
            if tag != "member" || empty {
                return Err(bad());
            }
            self.skip_ws();
            let (tag, empty) = self.open()?;
            if tag != "name" || empty {
                return Err(bad());
            }
            let name = self.text_until_tag()?.trim().to_string();
            if name.is_empty() {
                return Err(bad());
            }
            self.close("name")?;
            let value = self.value(depth + 1)?;
            self.close("member")?;
            if members.iter().any(|(have, _)| have == &name) {
                return Err(bad());
            }
            members.push((name, value));
        }
        Ok(Value::Struct(members))
    }
}

/// A named entity that is not the five XML ones, or a second pass over the
/// text it produced, would be an expansion. Neither happens.
fn decode_entities(raw: &str) -> Result<String> {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            let ch = raw[i..].chars().next().ok_or_else(bad)?;
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let rest = &raw[i + 1..];
        let Some(end) = rest.find(';') else {
            return Err(bad());
        };
        if end == 0 {
            return Err(bad());
        }
        let entity = &rest[..end];
        let ch = match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            other if other.as_bytes().first() == Some(&b'#') => numbered(other)?,
            _ => return Err(bad()),
        };
        out.push(ch);
        i += end + 2;
    }
    Ok(out)
}

fn numbered(entity: &str) -> Result<char> {
    let digits = &entity[1..];
    let code = if let Some(hex) = digits
        .strip_prefix('x')
        .or_else(|| digits.strip_prefix('X'))
    {
        if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(bad());
        }
        u32::from_str_radix(hex, 16).map_err(|_| bad())?
    } else if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(bad());
    } else {
        digits.parse::<u32>().map_err(|_| bad())?
    };
    char::from_u32(code).ok_or_else(bad)
}

fn decode_call(body: &str) -> Result<Call> {
    if body.len() > MOST_BYTES {
        return Err(too_large());
    }
    if body.contains("<!") {
        return Err(bad());
    }
    let body = body.strip_prefix('\u{feff}').unwrap_or(body);
    let mut cur = Cur {
        s: body,
        i: 0,
        nodes: 0,
    };
    cur.skip_ws();
    while cur.starts("<?") {
        let Some(end) = cur.rest().find("?>") else {
            return Err(bad());
        };
        cur.i += end + 2;
        cur.skip_ws();
    }
    let (root, empty) = cur.open()?;
    if root != "methodCall" || empty {
        return Err(bad());
    }
    cur.skip_ws();
    let (tag, empty) = cur.open()?;
    if tag != "methodName" || empty {
        return Err(bad());
    }
    let name = cur.text_until_tag()?.trim().to_string();
    if name.is_empty() {
        return Err(bad());
    }
    cur.close("methodName")?;
    let mut params = Vec::new();
    cur.skip_ws();
    if cur.starts("<") && !cur.starts("</") {
        let (tag, empty) = cur.open()?;
        if tag != "params" {
            return Err(bad());
        }
        if !empty {
            loop {
                cur.skip_ws();
                if cur.starts("</") {
                    break;
                }
                let (tag, empty) = cur.open()?;
                if tag != "param" || empty {
                    return Err(bad());
                }
                params.push(cur.value(1)?);
                cur.close("param")?;
            }
            cur.close("params")?;
        }
    }
    cur.close("methodCall")?;
    cur.skip_ws();
    if cur.i != cur.s.len() {
        return Err(bad());
    }
    Ok(Call { name, params })
}

fn escape(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn write_value(out: &mut String, value: &Value) {
    out.push_str("<value>");
    match value {
        Value::Int(number) => {
            out.push_str("<int>");
            out.push_str(&number.to_string());
            out.push_str("</int>");
        }
        Value::Bool(bit) => {
            out.push_str("<boolean>");
            out.push(if *bit { '1' } else { '0' });
            out.push_str("</boolean>");
        }
        Value::Str(text) => {
            out.push_str("<string>");
            escape(out, text);
            out.push_str("</string>");
        }
        Value::Double(text) => {
            out.push_str("<double>");
            escape(out, text);
            out.push_str("</double>");
        }
        Value::Date(text) => {
            out.push_str("<dateTime.iso8601>");
            escape(out, text);
            out.push_str("</dateTime.iso8601>");
        }
        Value::Bytes(text) => {
            out.push_str("<base64>");
            escape(out, text);
            out.push_str("</base64>");
        }
        Value::Nil => out.push_str("<nil/>"),
        Value::Array(items) => {
            out.push_str("<array><data>");
            for item in items {
                write_value(out, item);
            }
            out.push_str("</data></array>");
        }
        Value::Struct(members) => {
            out.push_str("<struct>");
            for (name, item) in members {
                out.push_str("<member><name>");
                escape(out, name);
                out.push_str("</name>");
                write_value(out, item);
                out.push_str("</member>");
            }
            out.push_str("</struct>");
        }
    }
    out.push_str("</value>");
}

fn encode_ok(value: &Value) -> String {
    let mut out = String::from("<?xml version=\"1.0\"?><methodResponse><params><param>");
    write_value(&mut out, value);
    out.push_str("</param></params></methodResponse>");
    out
}

/// A fault the JSON door would have answered with this error. The code is the
/// door's code; the number is its HTTP status. The response itself is 200,
/// which is how XML-RPC carries a fault.
fn fault_of(err: &AppError) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\"?><methodResponse><fault><value><struct>\
         <member><name>faultCode</name><value><int>",
    );
    out.push_str(&i64::from(err.status).to_string());
    out.push_str("</int></value></member><member><name>faultString</name><value><string>");
    escape(&mut out, &err.code);
    out.push_str("</string></value></member></struct></value></fault></methodResponse>");
    out
}

fn xml_response(result: Result<Value>) -> Response {
    let body = match result {
        Ok(value) => encode_ok(&value),
        Err(err) => fault_of(&err),
    };
    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/xml; charset=utf-8"),
        )],
        body,
    )
        .into_response()
}

fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Int(number) => serde_json::Value::Number((*number).into()),
        Value::Bool(bit) => serde_json::Value::Bool(*bit),
        Value::Str(text) | Value::Double(text) | Value::Date(text) | Value::Bytes(text) => {
            serde_json::Value::String(text.clone())
        }
        Value::Nil => serde_json::Value::Null,
        Value::Array(items) => serde_json::Value::Array(items.iter().map(to_json).collect()),
        Value::Struct(members) => {
            let mut map = serde_json::Map::new();
            for (key, item) in members {
                map.insert(key.clone(), to_json(item));
            }
            serde_json::Value::Object(map)
        }
    }
}

fn from_json(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Nil,
        serde_json::Value::Bool(bit) => Value::Bool(*bit),
        serde_json::Value::Number(number) => {
            if let Some(whole) = number.as_i64() {
                Value::Int(whole)
            } else {
                Value::Double(number.to_string())
            }
        }
        serde_json::Value::String(text) => Value::Str(text.clone()),
        serde_json::Value::Array(items) => Value::Array(items.iter().map(from_json).collect()),
        serde_json::Value::Object(map) => Value::Struct(
            map.iter()
                .map(|(key, item)| (key.clone(), from_json(item)))
                .collect(),
        ),
    }
}

fn model_name(model: &str) -> Result<()> {
    let ok = !model.is_empty()
        && model.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        });
    if ok {
        Ok(())
    } else {
        Err(call_error().with("model", model))
    }
}

fn action(model: &str, verb: &str) -> String {
    format!("{model}.{verb}")
}

fn text_of(value: &Value) -> Option<&str> {
    match value {
        Value::Str(text) => Some(text),
        _ => None,
    }
}

fn object_of(value: &Value) -> Result<serde_json::Map<String, serde_json::Value>> {
    let Value::Struct(members) = value else {
        return Err(call_error());
    };
    let mut map = serde_json::Map::new();
    for (key, item) in members {
        map.insert(key.clone(), to_json(item));
    }
    Ok(map)
}

/// A domain `[['name', 'ilike', 'ada']]` becomes the list's `query`. Anything
/// else is left for the action, which ignores a field it does not know.
fn query_of(domain: &Value) -> Option<String> {
    let Value::Array(clauses) = domain else {
        return None;
    };
    for clause in clauses {
        let Value::Array(parts) = clause else {
            continue;
        };
        if parts.len() != 3 {
            continue;
        }
        let (Some(field), Some(op), Some(word)) =
            (text_of(&parts[0]), text_of(&parts[1]), text_of(&parts[2]))
        else {
            continue;
        };
        let op = op.to_ascii_lowercase();
        if (field == "name" || field == "query") && (op == "ilike" || op == "=" || op == "==") {
            return Some(word.to_string());
        }
    }
    None
}

fn one_id(value: &Value) -> Result<String> {
    match value {
        Value::Str(text) if !text.is_empty() => Ok(text.clone()),
        Value::Int(number) => Ok(number.to_string()),
        _ => Err(call_error()),
    }
}

fn id_list(value: &Value) -> Result<Vec<String>> {
    match value {
        Value::Array(items) => items.iter().map(one_id).collect(),
        other => Ok(vec![one_id(other)?]),
    }
}

fn search_input(args: &[Value], kwargs: &Value) -> Result<serde_json::Value> {
    let mut map = object_of(kwargs)?;
    if let Some(first) = args.first() {
        match first {
            Value::Array(_) => {
                if let Some(query) = query_of(first) {
                    map.insert("query".into(), serde_json::Value::String(query));
                }
                map.insert("domain".into(), to_json(first));
            }
            Value::Struct(_) => {
                for (key, item) in object_of(first)? {
                    map.insert(key, item);
                }
            }
            _ => return Err(call_error()),
        }
    }
    Ok(serde_json::Value::Object(map))
}

fn records_of(args: &[Value], kwargs: &Value) -> Result<Vec<serde_json::Value>> {
    match args.first() {
        Some(Value::Array(items)) => {
            if items.is_empty() {
                return Err(call_error());
            }
            items
                .iter()
                .map(|item| Ok(serde_json::Value::Object(object_of(item)?)))
                .collect()
        }
        Some(Value::Struct(_)) => args
            .iter()
            .map(|item| Ok(serde_json::Value::Object(object_of(item)?)))
            .collect(),
        None => {
            let map = object_of(kwargs)?;
            if map.is_empty() {
                return Err(call_error());
            }
            Ok(vec![serde_json::Value::Object(map)])
        }
        Some(_) => Err(call_error()),
    }
}

fn per_id(
    model: &str,
    verb: &str,
    args: &[Value],
    kwargs: &Value,
) -> Result<Vec<(String, serde_json::Value)>> {
    let ids = match args.first() {
        Some(value) => id_list(value)?,
        None => return Err(call_error()),
    };
    if ids.is_empty() {
        return Err(call_error());
    }
    let mut vals = object_of(kwargs)?;
    if let Some(second) = args.get(1) {
        for (key, item) in object_of(second)? {
            vals.insert(key, item);
        }
    }
    let name = action(model, verb);
    Ok(ids
        .into_iter()
        .map(|id| {
            let mut one = vals.clone();
            one.insert("id".into(), serde_json::Value::String(id));
            (name.clone(), serde_json::Value::Object(one))
        })
        .collect())
}

fn unlink_verb(registry: &Registry, model: &str) -> Result<&'static str> {
    if registry.get(&action(model, "archive")).is_ok() {
        Ok("archive")
    } else {
        registry.get(&action(model, "delete"))?;
        Ok("delete")
    }
}

fn plan(
    registry: &Registry,
    model: &str,
    method: &str,
    args: &[Value],
    kwargs: &Value,
) -> Result<Plan> {
    model_name(model)?;
    match method {
        "search_read" => Ok(Plan {
            calls: vec![(action(model, "list"), search_input(args, kwargs)?)],
            many_are_true: false,
        }),
        "read" => {
            let ids = match args.first() {
                Some(value) => id_list(value)?,
                None => return Err(call_error()),
            };
            if ids.is_empty() {
                return Err(call_error());
            }
            Ok(Plan {
                calls: ids
                    .into_iter()
                    .map(|id| (action(model, "get"), serde_json::json!({ "id": id })))
                    .collect(),
                many_are_true: false,
            })
        }
        "create" => {
            let records = records_of(args, kwargs)?;
            Ok(Plan {
                calls: records
                    .into_iter()
                    .map(|input| (action(model, "create"), input))
                    .collect(),
                many_are_true: false,
            })
        }
        "write" => Ok(Plan {
            calls: per_id(model, "update", args, kwargs)?,
            many_are_true: true,
        }),
        "unlink" => Ok(Plan {
            calls: per_id(model, unlink_verb(registry, model)?, args, kwargs)?,
            many_are_true: true,
        }),
        other => Err(unknown(other)),
    }
}

/// Run the planned calls. The first refusal stops the rest, in the registry's
/// own words. The `uid` has to be the key's person.
async fn run(
    registry: &Registry,
    ctx: &Ctx,
    uid: &str,
    model: &str,
    method: &str,
    args: &[Value],
    kwargs: &Value,
) -> Result<Value> {
    if uid != ctx.principal().user {
        return Err(AppError::forbidden("xmlrpc.not_the_key_s_user"));
    }
    let planned = plan(registry, model, method, args, kwargs)?;
    let mut answers = Vec::with_capacity(planned.calls.len());
    for (name, input) in planned.calls {
        answers.push(registry.call(ctx, &name, input).await?);
    }
    if planned.many_are_true && answers.len() > 1 {
        return Ok(Value::Bool(true));
    }
    if answers.len() == 1 {
        return Ok(from_json(&answers[0]));
    }
    Ok(Value::Array(answers.iter().map(from_json).collect()))
}

fn version_value() -> Value {
    Value::Struct(vec![
        (
            "server_version".into(),
            Value::Str(env!("CARGO_PKG_VERSION").into()),
        ),
        ("server_serie".into(), Value::Str("0.1".into())),
        ("protocol_version".into(), Value::Int(1)),
    ])
}

fn same_database(api: &Api, headers: &HeaderMap, db: &str) -> Result<()> {
    if db.is_empty() {
        return Ok(());
    }
    let tenant = api.served.workspace_of(headers)?;
    if db == tenant.as_str() {
        Ok(())
    } else {
        Err(AppError::new("xmlrpc.wrong_database").with("database", db))
    }
}

fn string_param(params: &[Value], index: usize) -> Result<String> {
    match params.get(index) {
        Some(Value::Str(text)) => Ok(text.clone()),
        _ => Err(call_error()),
    }
}

/// `authenticate(db, login, password, env)`. A secret that is not an API key
/// is `false`, and the database is not asked who that password belongs to.
/// The login is the call's shape, not an address we look up: the key names
/// the account, and the answer is that account's id.
async fn authenticate(api: &Api, headers: &HeaderMap, params: &[Value]) -> Result<Value> {
    let db = string_param(params, 0)?;
    same_database(api, headers, &db)?;
    let _login = string_param(params, 1)?;
    let secret = match params.get(2) {
        Some(Value::Str(text)) => text.as_str(),
        _ => "",
    };
    if !secret.starts_with(xlarge_platform::apikeys::PREFIX) {
        return Ok(Value::Bool(false));
    }
    let tenant = api.served.workspace_of(headers)?;
    match Ctx::open(&api.db, &api.files, tenant.as_str(), secret).await {
        Ok(ctx) => Ok(Value::Str(ctx.principal().user.clone())),
        Err(err) if err.status == 401 => Ok(Value::Bool(false)),
        Err(err) => Err(err),
    }
}

/// Digits, one optional dot, and an optional exponent. Not a float: the text
/// is what is kept, and `nan` or `inf` is not a number this door takes.
fn decimal_text(text: &str) -> bool {
    let rest = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (body, exponent) = match rest.find(['e', 'E']) {
        Some(at) => (&rest[..at], Some(&rest[at + 1..])),
        None => (rest, None),
    };
    let mut digits = 0;
    let mut dots = 0;
    for byte in body.bytes() {
        if byte.is_ascii_digit() {
            digits += 1;
        } else if byte == b'.' {
            dots += 1;
        } else {
            return false;
        }
    }
    if digits == 0 || dots > 1 {
        return false;
    }
    let Some(exponent) = exponent else {
        return true;
    };
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    !exponent.is_empty() && exponent.bytes().all(|byte| byte.is_ascii_digit())
}

async fn answer_common(api: &Api, headers: &HeaderMap, body: &[u8]) -> Result<Value> {
    let text = std::str::from_utf8(body).map_err(|_| bad())?;
    let call = decode_call(text)?;
    match call.name.as_str() {
        "version" => Ok(version_value()),
        "authenticate" => authenticate(api, headers, &call.params).await,
        other => Err(unknown(other)),
    }
}

fn uid_of(value: &Value) -> Result<String> {
    match value {
        Value::Str(text) if !text.is_empty() => Ok(text.clone()),
        Value::Int(number) => Ok(number.to_string()),
        _ => Err(call_error()),
    }
}

/// `execute_kw(db, uid, password, model, method, args, kwargs)`. A password
/// is a fault before any workspace is opened.
async fn execute(api: &Api, headers: &HeaderMap, params: &[Value]) -> Result<Value> {
    if params.len() < 5 {
        return Err(call_error());
    }
    let secret = match &params[2] {
        Value::Str(text) => text.as_str(),
        _ => "",
    };
    if !secret.starts_with(xlarge_platform::apikeys::PREFIX) {
        return Err(AppError::unauthorized("identity.no_session"));
    }
    let db = string_param(params, 0)?;
    same_database(api, headers, &db)?;
    let uid = uid_of(&params[1])?;
    let model = string_param(params, 3)?;
    let method = string_param(params, 4)?;
    let args = match params.get(5) {
        None => Vec::new(),
        Some(Value::Array(items)) => items.clone(),
        Some(_) => return Err(call_error()),
    };
    let kwargs = match params.get(6) {
        None | Some(Value::Nil) => Value::Struct(Vec::new()),
        Some(value @ Value::Struct(_)) => value.clone(),
        Some(_) => return Err(call_error()),
    };
    let tenant = api.served.workspace_of(headers)?;
    let ctx = Ctx::open(&api.db, &api.files, tenant.as_str(), secret).await?;
    run(&api.registry, &ctx, &uid, &model, &method, &args, &kwargs).await
}

async fn answer_object(api: &Api, headers: &HeaderMap, body: &[u8]) -> Result<Value> {
    let text = std::str::from_utf8(body).map_err(|_| bad())?;
    let call = decode_call(text)?;
    match call.name.as_str() {
        "execute_kw" => execute(api, headers, &call.params).await,
        other => Err(unknown(other)),
    }
}

async fn common(State(api): State<Api>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    xml_response(answer_common(&api, &headers, &body).await)
}

async fn object(State(api): State<Api>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    xml_response(answer_object(&api, &headers, &body).await)
}

fn limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MOST_BYTES)
}

/// The two routes, still waiting for the door's state. `router` merges this
/// so the guard and the rate limit see `/xmlrpc/` the way they see `/api/`.
pub(crate) fn routes() -> Router<Api> {
    Router::new()
        .route("/xmlrpc/2/common", post(common).layer(limit()))
        .route("/xmlrpc/2/object", post(object).layer(limit()))
}

/// The routes with a state, and without the product the full door asks for.
/// A test posts a real body here.
#[cfg(test)]
fn serve(api: Api) -> Router {
    routes().with_state(api)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    use xlarge_platform::context::Ctx;
    use xlarge_platform::db::{Db, TenantId};
    use xlarge_platform::files::Store;
    use xlarge_platform::registry::{ActionDef, ActionKind, ActionResult};
    use xlarge_platform::tenant::{self, NewTenant};

    use crate::Limits;
    use crate::workspaces::{Served, Turns};

    fn echo(_ctx: Ctx, input: serde_json::Value) -> ActionResult {
        Box::pin(async move { Ok(input) })
    }

    fn defined(name: &'static str, permission: &'static str, kind: ActionKind) -> ActionDef {
        ActionDef {
            name,
            permission,
            kind,
            confirm: false,
            script_safe: false,
            summary: "Echo the input, for the XML-RPC mapping.",
            personal: &[],
            handler: echo,
        }
    }

    async fn posted(app: &Router, path: &str, xml: &str) -> (StatusCode, String) {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header("content-type", "text/xml")
                    .body(Body::from(xml.to_string()))
                    .expect("a request"),
            )
            .await
            .expect("a response");
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), MOST_BYTES)
            .await
            .expect("a body");
        (status, String::from_utf8(bytes.to_vec()).expect("utf-8"))
    }

    async fn door() -> Router {
        let api = Api {
            db: Db::in_memory().await.expect("a database"),
            files: Store::in_memory(),
            registry: Registry::new(),
            served: Served::One(TenantId::parse("acme").expect("a key")),
            turns: Turns::default(),
            limits: Limits::testing(),
            client_header: None,
        };
        serve(api)
    }

    #[test]
    fn a_refusal_is_a_fault_with_the_door_s_code() {
        let xml = fault_of(&AppError::forbidden("product.not_allowed"));
        assert!(xml.contains("product.not_allowed"), "{xml}");
        assert!(xml.contains("<int>403</int>"), "{xml}");
    }

    #[test]
    fn a_double_keeps_its_text_and_an_entity_is_decoded_once() {
        let body = r#"<?xml version="1.0"?>
            <methodCall>
              <methodName>execute_kw</methodName>
              <params>
                <param><value><double>10.50</double></value></param>
                <param><value><string>&#38;lt;</string></value></param>
                <param><value><base64>aGVsbG8=</base64></value></param>
                <param><value><nil/></value></param>
              </params>
            </methodCall>"#;
        let call = decode_call(body).expect("a call");
        assert_eq!(call.params[0], Value::Double("10.50".into()));
        assert_eq!(to_json(&call.params[0]), serde_json::json!("10.50"));
        assert_eq!(call.params[1], Value::Str("&lt;".into()));
        assert_eq!(call.params[2], Value::Bytes("aGVsbG8=".into()));
        assert_eq!(call.params[3], Value::Nil);
        let encoded = encode_ok(&call.params[0]);
        assert!(encoded.contains("<double>10.50</double>"), "{encoded}");
        assert!(!encoded.contains("10.5<"), "{encoded}");
        assert!(
            decode_call(
                r#"<methodCall><methodName>version</methodName><params>
            <param><value><double>nan</double></value></param></params></methodCall>"#
            )
            .is_err()
        );
    }

    #[test]
    fn a_doctype_and_an_unknown_entity_are_refused() {
        let doctype = r#"<?xml version="1.0"?>
            <!DOCTYPE foo [<!ENTITY x "y">]>
            <methodCall><methodName>version</methodName></methodCall>"#;
        assert_eq!(
            decode_call(doctype).expect_err("a doctype").code,
            "xmlrpc.bad_body"
        );
        let named = r#"<?xml version="1.0"?>
            <methodCall><methodName>version</methodName>
            <params><param><value><string>&boom;</string></value></param></params>
            </methodCall>"#;
        assert_eq!(
            decode_call(named).expect_err("an entity").code,
            "xmlrpc.bad_body"
        );
    }

    #[test]
    fn a_duplicate_member_and_a_deep_tree_are_refused() {
        let dup = r#"<?xml version="1.0"?><methodCall><methodName>version</methodName><params>
            <param><value><struct>
              <member><name>a</name><value><int>1</int></value></member>
              <member><name>a</name><value><int>2</int></value></member>
            </struct></value></param></params></methodCall>"#;
        assert_eq!(
            decode_call(dup).expect_err("a duplicate").code,
            "xmlrpc.bad_body"
        );
        let mut nested = String::new();
        for _ in 0..MOST_DEPTH + 2 {
            nested.push_str("<value><array><data>");
        }
        nested.push_str("<value><int>1</int></value>");
        for _ in 0..MOST_DEPTH + 2 {
            nested.push_str("</data></array></value>");
        }
        let body = format!(
            "<?xml version=\"1.0\"?><methodCall><methodName>version</methodName><params><param>{nested}</param></params></methodCall>"
        );
        assert_eq!(
            decode_call(&body).expect_err("too deep").code,
            "xmlrpc.bad_body"
        );
        let huge = format!("<methodCall>{}</methodCall>", " ".repeat(MOST_BYTES));
        assert_eq!(
            decode_call(&huge).expect_err("too big").code,
            "xmlrpc.too_large"
        );
    }

    #[test]
    fn search_read_write_and_unlink_map_onto_the_registry() {
        let mut registry = Registry::new();
        registry
            .add([
                defined("shell.list", "shell.public", ActionKind::Read),
                defined("shell.get", "shell.public", ActionKind::Read),
                defined("shell.create", "shell.write", ActionKind::Write),
                defined("shell.update", "shell.write", ActionKind::Write),
                defined("shell.archive", "shell.write", ActionKind::Write),
                defined("shell.delete", "shell.write", ActionKind::Write),
            ])
            .expect("the actions");
        let domain = Value::Array(vec![Value::Array(vec![
            Value::Str("name".into()),
            Value::Str("ilike".into()),
            Value::Str("ada".into()),
        ])]);
        let kwargs = Value::Struct(vec![("limit".into(), Value::Int(10))]);
        let planned = plan(&registry, "shell", "search_read", &[domain], &kwargs).expect("a plan");
        assert_eq!(planned.calls[0].0, "shell.list");
        assert_eq!(planned.calls[0].1["query"], "ada");
        assert_eq!(planned.calls[0].1["limit"], 10);

        let ids = Value::Array(vec![Value::Str("one".into()), Value::Int(2)]);
        let vals = Value::Struct(vec![("name".into(), Value::Str("Ada".into()))]);
        let planned = plan(
            &registry,
            "shell",
            "write",
            &[ids.clone(), vals],
            &Value::Struct(vec![]),
        )
        .expect("a write");
        assert_eq!(planned.calls.len(), 2);
        assert!(planned.many_are_true);
        assert_eq!(planned.calls[0].0, "shell.update");
        assert_eq!(planned.calls[0].1["id"], "one");
        assert_eq!(planned.calls[1].1["id"], "2");
        assert_eq!(planned.calls[0].1["name"], "Ada");

        let planned =
            plan(&registry, "shell", "unlink", &[ids], &Value::Struct(vec![])).expect("an unlink");
        assert_eq!(planned.calls[0].0, "shell.archive");

        let mut only_delete = Registry::new();
        only_delete
            .add([defined("shell.delete", "shell.write", ActionKind::Write)])
            .expect("delete");
        let planned = plan(
            &only_delete,
            "shell",
            "unlink",
            &[Value::Array(vec![Value::Str("one".into())])],
            &Value::Struct(vec![]),
        )
        .expect("delete");
        assert_eq!(planned.calls[0].0, "shell.delete");
        assert!(
            plan(
                &registry,
                "Shell",
                "search_read",
                &[],
                &Value::Struct(vec![])
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn a_real_xmlrpc_body_answers_version_and_refuses_a_password() {
        let app = door().await;
        let version = "<?xml version=\"1.0\"?>\n\
            <methodCall>\n\
            <methodName>version</methodName>\n\
            <params></params>\n\
            </methodCall>";
        let (status, body) = posted(&app, "/xmlrpc/2/common", version).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("<string>0.1.0</string>"), "{body}");
        assert!(body.contains("<name>protocol_version</name>"), "{body}");

        // The shape an existing XML-RPC client posts. The third argument is a
        // password.
        // No workspace was created, so opening a session would be a fault
        // about a missing tenant rather than a boolean false.
        let authenticate = "<?xml version='1.0'?>\n\
            <methodCall>\n\
            <methodName>authenticate</methodName>\n\
            <params>\n\
            <param><value><string>acme</string></value></param>\n\
            <param><value><string>ada@example.com</string></value></param>\n\
            <param><value><string>hunter2</string></value></param>\n\
            <param><value><struct></struct></value></param>\n\
            </params>\n\
            </methodCall>";
        let (status, body) = posted(&app, "/xmlrpc/2/common", authenticate).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("<boolean>0</boolean>"), "{body}");
        assert!(!body.contains("tenant.not_found"), "{body}");

        let execute = "<?xml version=\"1.0\"?>\n\
            <methodCall>\n\
            <methodName>execute_kw</methodName>\n\
            <params>\n\
            <param><value><string>acme</string></value></param>\n\
            <param><value><int>2</int></value></param>\n\
            <param><value><string>hunter2</string></value></param>\n\
            <param><value><string>partners</string></value></param>\n\
            <param><value><string>search_read</string></value></param>\n\
            <param><value><array><data>\n\
              <value><array><data></data></array></value>\n\
            </data></array></value></param>\n\
            <param><value><struct>\n\
              <member><name>limit</name><value><int>5</int></value></member>\n\
            </struct></value></param>\n\
            </params>\n\
            </methodCall>";
        let parsed = decode_call(execute).expect("the real body");
        assert_eq!(parsed.name, "execute_kw");
        assert_eq!(parsed.params[2], Value::Str("hunter2".into()));
        assert_eq!(parsed.params[4], Value::Str("search_read".into()));
        let (status, body) = posted(&app, "/xmlrpc/2/object", execute).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("identity.no_session"), "{body}");
        assert!(body.contains("<int>401</int>"), "{body}");
        assert!(!body.contains("tenant.not_found"), "{body}");

        let doctype = "<!DOCTYPE foo [<!ENTITY xxe \"boom\">]>\
            <methodCall><methodName>version</methodName></methodCall>";
        let (status, body) = posted(&app, "/xmlrpc/2/common", doctype).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("xmlrpc.bad_body"), "{body}");
    }

    #[tokio::test]
    async fn search_read_calls_the_list_and_the_wrong_person_is_refused() {
        let db = Db::in_memory().await.expect("a database");
        tenant::create(
            &db,
            NewTenant {
                key: "acme".into(),
                name: "Acme".into(),
                timezone: None,
                base_currency: None,
                state: None,
            },
        )
        .await
        .expect("a workspace");
        let files = Store::in_memory();
        let ctx = Ctx::stranger(&db, &files, "acme")
            .await
            .expect("a stranger");
        let mut registry = Registry::new();
        registry
            .add([
                defined("shell.list", "shell.public", ActionKind::Read),
                defined("shell.update", "shell.write", ActionKind::Write),
            ])
            .expect("the actions");
        let domain = Value::Array(vec![Value::Array(vec![
            Value::Str("name".into()),
            Value::Str("=".into()),
            Value::Str("ada".into()),
        ])]);
        let kwargs = Value::Struct(vec![("limit".into(), Value::Int(3))]);
        let answer = run(
            &registry,
            &ctx,
            "public",
            "shell",
            "search_read",
            &[domain],
            &kwargs,
        )
        .await
        .expect("the list");
        let Value::Struct(members) = answer else {
            panic!("the list's own answer");
        };
        let query = members.iter().find(|(key, _)| key == "query");
        assert_eq!(query, Some(&("query".into(), Value::Str("ada".into()))));

        let wrong = run(
            &registry,
            &ctx,
            "someone-else",
            "shell",
            "search_read",
            &[],
            &Value::Struct(vec![]),
        )
        .await
        .expect_err("the wrong person");
        assert_eq!(wrong.code, "xmlrpc.not_the_key_s_user");
        assert_eq!(wrong.status, 403);

        let refused = run(
            &registry,
            &ctx,
            "public",
            "shell",
            "write",
            &[
                Value::Array(vec![Value::Str("one".into())]),
                Value::Struct(vec![]),
            ],
            &Value::Struct(vec![]),
        )
        .await
        .expect_err("a stranger may not write");
        assert_eq!(refused.code, "identity.no_session");
    }
}
