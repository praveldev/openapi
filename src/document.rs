//! Turns the compiled routes of an application into the operations of a document.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

use pravel::{
    AppError, CompiledRoute, HandlerInfo, Method, ParamInfo, ParamType, RouteDescription,
    StatusCode, StreamableFile, TypeRef, Version,
};
use serde_json::{Map, Value, json};

use crate::{
    builder::{DocumentConfig, Settings},
    decorators::{Content, ENTRIES, Entry},
    schemas::{SchemaFn, Schemas, Side, free_name, lookup, remove_null},
};

/// Creates the error of this crate.
pub(crate) fn error(reason: impl Into<String>) -> AppError {
    AppError::extension("openapi", reason)
}

/// One operation to write: a route with the handler that documents it.
struct Operation<'a> {
    route: &'a CompiledRoute,
    description: &'a RouteDescription,
    /// What the controller and then the route declare.
    entries: Vec<&'a Entry>,
    /// What the operation id ends with: the version and, for an `all` route, the method.
    suffix: String,
}

impl Operation<'_> {
    /// Returns `Controller::method`.
    fn handler(&self) -> String {
        let class = self.description.class.name();
        format!("{class}::{}", self.description.handler.name())
    }

    /// Returns the last thing that `pick` finds: what the route says wins over what the controller says, and the
    /// attribute applied last over the earlier ones.
    fn last<'a, T: 'a>(&'a self, pick: impl FnMut(&'a &Entry) -> Option<T>) -> Option<T> {
        self.entries.iter().rev().find_map(pick)
    }
}

/// Returns what the decorators declare for a controller and then for a route.
fn entries(description: &RouteDescription) -> Vec<&Entry> {
    let class = description.class.metadata().get(&ENTRIES);
    let handler = description.handler.metadata().get(&ENTRIES);
    class.into_iter().chain(handler).flatten().collect()
}

/// Tells whether `api_exclude` is on the route or its controller.
fn excluded(description: &RouteDescription) -> bool {
    let entries = entries(description);
    entries.iter().any(|entry| matches!(entry, Entry::Exclude))
}

/// Returns the versions a handler names, and whether it also answers a request without one.
fn versions(version: Option<&Version>) -> (Vec<&str>, bool) {
    match version {
        Some(Version::One(version)) => (vec![version.as_ref()], false),
        Some(Version::List {
            versions, neutral, ..
        }) => (versions.iter().map(AsRef::as_ref).collect(), *neutral),
        _ => (Vec::new(), true),
    }
}

/// Picks the handler that documents a route, `None` to leave the route out. Fails when the version is not in the
/// path, several handlers answer and no version is chosen.
fn pick<'a>(
    route: &'a CompiledRoute,
    settings: &Settings,
) -> Result<Option<&'a RouteDescription>, AppError> {
    let mut all = route.descriptions();
    let chosen = if route.pipeline().is_some() {
        all.next()
    } else if let Some(wanted) = &settings.for_version {
        let all: Vec<_> = all.collect();
        let names =
            |d: &&&RouteDescription| versions(d.version.as_ref()).0.contains(&wanted.as_str());
        let neutral = |d: &&&RouteDescription| versions(d.version.as_ref()).1;
        let found = all.iter().find(names).or_else(|| all.iter().find(neutral));
        found.copied()
    } else {
        let mut shown = all.filter(|d| !excluded(d));
        let first = shown.next();
        if shown.next().is_some() {
            return Err(error(format!(
                "`{} {}` has several versions, and the version is not in the path. Choose one with \
                 `DocumentBuilder::for_version`",
                route.method(),
                route.path()
            )));
        }
        first
    };
    Ok(chosen.filter(|d| !excluded(d)))
}

/// Returns the name of the operation in a path item, `None` for a method that OpenAPI cannot describe.
fn method_key(method: &Method) -> Option<String> {
    let key = method.as_str().to_ascii_lowercase();
    let known = [
        "get", "put", "post", "delete", "options", "head", "patch", "trace",
    ];
    known.contains(&key.as_str()).then_some(key)
}

/// Lists the operations of the document, in route order.
fn operations<'a>(
    routes: &'a [CompiledRoute],
    settings: &Settings,
) -> Result<Vec<Operation<'a>>, AppError> {
    let key = |d: &RouteDescription| Arc::as_ptr(&d.handler).cast::<HandlerInfo>() as usize;
    // A handler with several methods is an `all` route.
    let mut methods: HashMap<usize, BTreeSet<&str>> = HashMap::new();
    for route in routes {
        for description in route.descriptions() {
            let known = methods.entry(key(description)).or_default();
            known.insert(route.method().as_str());
        }
    }
    // How often a handler was met for a method: with versions in the path, the n-th time is its n-th version.
    let mut met: HashMap<(usize, &str), usize> = HashMap::new();
    let mut operations = Vec::new();
    for route in routes {
        let Some(method) = method_key(route.method()) else {
            continue;
        };
        let Some(description) = pick(route, settings)? else {
            continue;
        };
        let (named, _) = versions(description.version.as_ref());
        let version = if route.pipeline().is_some() {
            let nth = met
                .entry((key(description), route.method().as_str()))
                .or_default();
            let version = named.get(*nth).copied();
            *nth = nth.saturating_add(1);
            version
        } else {
            let wanted = settings.for_version.as_deref();
            let wanted = wanted.and_then(|wanted| named.iter().find(|n| **n == wanted));
            wanted.or(named.first()).copied()
        };
        let mut suffix = version.map_or_else(String::new, |version| format!("_v{version}"));
        if methods.get(&key(description)).is_some_and(|m| m.len() > 1) {
            suffix = format!("{suffix}_{method}");
        }
        operations.push(Operation {
            route,
            description,
            entries: entries(description),
            suffix,
        });
    }
    Ok(operations)
}

/// Gives every operation its id. Fails when two were given one by hand.
fn operation_ids(operations: &[Operation<'_>]) -> Result<Vec<String>, AppError> {
    let manual = |operation: &Operation<'_>| {
        operation.last(|entry| match entry {
            Entry::OperationId(id) => Some(id.clone()),
            _ => None,
        })
    };
    let mut by_hand: BTreeMap<String, String> = BTreeMap::new();
    for operation in operations {
        let Some(id) = manual(operation) else {
            continue;
        };
        if let Some(first) = by_hand.insert(id.clone(), operation.handler()) {
            return Err(error(format!(
                "the operation id `{id}` is given to `{first}` and `{}`",
                operation.handler()
            )));
        }
    }
    let mut taken: BTreeSet<String> = by_hand.into_keys().collect();
    let ids = operations.iter().map(|operation| {
        manual(operation).unwrap_or_else(|| {
            let class = operation.description.class.name();
            let method = operation.description.handler.name();
            let base = format!("{class}_{method}{}", operation.suffix);
            let id = free_name(&base, "_", &taken);
            taken.insert(id.clone());
            id
        })
    });
    Ok(ids.collect())
}

/// The path of a route in OpenAPI form, with its parameters.
struct Template {
    path: String,
    /// Name of each parameter and whether it is a wildcard.
    params: Vec<(String, bool)>,
}

/// Writes `:id` and `*rest` as `{id}` and `{rest}`.
fn template(path: &str) -> Template {
    let mut params = Vec::new();
    let segments: Vec<String> = path
        .split('/')
        .map(|segment| {
            let name = segment.strip_prefix(':').map(|name| (name, false));
            match name.or_else(|| segment.strip_prefix('*').map(|name| (name, true))) {
                Some((name, wildcard)) => {
                    params.push((name.to_owned(), wildcard));
                    format!("{{{name}}}")
                }
                None => segment.to_owned(),
            }
        })
        .collect();
    Template {
        path: segments.join("/"),
        params,
    }
}

/// Splits a comment into its summary, up to the first sentence or paragraph, and the rest.
fn split_comment(comment: &str) -> (String, String) {
    let lines: Vec<&str> = comment
        .lines()
        .map(|line| line.strip_prefix(' ').unwrap_or(line).trim_end())
        .collect();
    let text = lines.join("\n");
    let text = text.trim();
    let sentence = [". ", ".\n"]
        .iter()
        .filter_map(|end| text.find(end))
        .map(|at| (at.saturating_add(1), at.saturating_add(1)))
        .min();
    let paragraph = text.find("\n\n").map(|at| (at, at));
    let cut = sentence.into_iter().chain(paragraph).min();
    let (summary, rest) = cut
        .and_then(|(end, start)| Some((text.get(..end)?, text.get(start..)?)))
        .unwrap_or((text, ""));
    (summary.replace('\n', " "), rest.trim().to_owned())
}

/// Returns a parameter object.
fn parameter(name: &str, place: &str, required: bool, schema: Value, description: &str) -> Value {
    let mut parameter = json!({ "name": name, "in": place, "schema": schema });
    if let Some(object) = parameter.as_object_mut() {
        if required {
            object.insert("required".to_owned(), true.into());
        }
        if !description.is_empty() {
            object.insert("description".to_owned(), description.into());
        }
    }
    parameter
}

/// Puts a parameter in the list, in place of the one with the same name and place.
fn set_parameter(parameters: &mut Vec<Value>, new: Value) {
    let same =
        |old: &&mut Value| old.get("name") == new.get("name") && old.get("in") == new.get("in");
    match parameters.iter_mut().find(same) {
        Some(old) => *old = new,
        None => parameters.push(new),
    }
}

/// Returns a content map with one media type and its schema.
fn content(media_type: &str, schema: Value) -> Value {
    let media = [("schema".to_owned(), schema)].into_iter().collect();
    Value::Object(
        [(media_type.to_owned(), Value::Object(media))]
            .into_iter()
            .collect(),
    )
}

/// What is collected while the operations are written.
struct Writer<'a> {
    settings: &'a Settings,
    schemas: Schemas,
    /// The types without a schema, one line per place, by type and place so that a place is listed once.
    missing: Vec<(String, String)>,
}

impl Writer<'_> {
    /// Finds the schema of a type, or notes that the place `place` of `operation` has none.
    fn find(&mut self, operation: &Operation<'_>, ty: TypeRef, place: &str) -> Option<SchemaFn> {
        let known = &operation.description.types.known;
        let found = lookup(ty, known, &self.settings.schemas);
        if found.is_none() {
            let route = operation.route;
            let key = format!("`{}`, {place} `{}`", ty.name(), operation.handler());
            let line = format!("  {key} ({} {})", route.method(), route.path());
            if !self.missing.iter().any(|(known, _)| *known == key) {
                self.missing.push((key, line));
            }
        }
        found
    }

    /// Writes the schema of an argument, `None` when its type has none.
    fn argument(
        &mut self,
        operation: &Operation<'_>,
        param: &ParamInfo,
        place: &str,
    ) -> Option<Value> {
        let schema = self.find(operation, param.ty, place)?;
        Some(self.schemas.write(Side::Request, schema))
    }

    /// Writes the parameters of an operation. Fails when a declared path parameter is not in the path.
    fn parameters(
        &mut self,
        operation: &Operation<'_>,
        template: &Template,
    ) -> Result<Vec<Value>, AppError> {
        let mut declared = Vec::new();
        for entry in &operation.entries {
            if let Entry::Param {
                place,
                name,
                description,
                schema,
            } = entry
            {
                declared.push((*place, name.as_str(), description.as_str(), *schema));
            }
        }
        let is_declared = |place: &str, name: &str| {
            let same =
                |d: &(&str, &str, &str, SchemaFn)| d.0 == place && d.1.eq_ignore_ascii_case(name);
            declared.iter().any(same)
        };
        let params = &operation.description.types.params;
        let mut parameters = Vec::new();
        for (name, wildcard) in &template.params {
            if is_declared("path", name) {
                continue;
            }
            let read = params.iter().find(|p| {
                p.metadata.kind == ParamType::Param && p.metadata.data.as_deref() == Some(name)
            });
            let schema = match read {
                Some(param) => {
                    let place = format!("the path parameter `{name}` of");
                    let mut schema = self.argument(operation, param, &place).unwrap_or_default();
                    remove_null(&mut schema);
                    schema
                }
                None => json!({ "type": "string" }),
            };
            let note = if *wildcard { "May contain `/`." } else { "" };
            parameters.push(parameter(name, "path", true, schema, note));
        }
        for param in params {
            let (place, what) = match param.metadata.kind {
                ParamType::Query => ("query", "the query parameter"),
                ParamType::Header => ("header", "the header"),
                _ => continue,
            };
            let Some(name) = param.metadata.data.as_deref() else {
                if place == "query" {
                    self.whole_query(operation, param, &mut parameters);
                }
                continue;
            };
            let ignored = ["accept", "content-type", "authorization"];
            if is_declared(place, name)
                || (place == "header" && ignored.iter().any(|i| i.eq_ignore_ascii_case(name)))
            {
                continue;
            }
            let Some(mut schema) = self.argument(operation, param, &format!("{what} `{name}` of"))
            else {
                continue;
            };
            let nullable = self.schemas.kinds(Side::Request, &schema).null;
            remove_null(&mut schema);
            let required = !nullable && !param.has_default;
            set_parameter(
                &mut parameters,
                parameter(name, place, required, schema, ""),
            );
        }
        for (place, name, description, schema) in declared {
            if place == "path" && !template.params.iter().any(|(known, _)| known == name) {
                return Err(error(format!(
                    "`{}` declares the path parameter `{name}`, but the path is `{}`",
                    operation.handler(),
                    operation.route.path()
                )));
            }
            let mut schema = self.schemas.write(Side::Request, schema);
            let nullable = self.schemas.kinds(Side::Request, &schema).null;
            remove_null(&mut schema);
            let has_default = params
                .iter()
                .any(|p| p.has_default && p.metadata.data.as_deref() == Some(name));
            let required = place == "path" || (!nullable && !has_default);
            let new = parameter(name, place, required, schema, description);
            set_parameter(&mut parameters, new);
        }
        Ok(parameters)
    }

    /// Writes a query read as a whole: one parameter for each property of a struct, else one parameter that means
    /// the same request.
    fn whole_query(
        &mut self,
        operation: &Operation<'_>,
        param: &ParamInfo,
        parameters: &mut Vec<Value>,
    ) {
        let Some(mut schema) = self.argument(operation, param, "the query of") else {
            return;
        };
        let target = self.schemas.follow(Side::Request, &schema);
        let union = ["oneOf", "anyOf", "allOf"]
            .iter()
            .any(|key| target.get(key).is_some());
        let properties = target.get("properties").and_then(Value::as_object);
        if let Some(properties) = properties.filter(|_| !union) {
            let required = target.get("required").and_then(Value::as_array);
            for (name, property) in properties {
                let mut property = property.clone();
                remove_null(&mut property);
                let description = property
                    .as_object_mut()
                    .and_then(|object| object.remove("description"));
                let description = description.as_ref().and_then(Value::as_str);
                let required = required.is_some_and(|names| names.iter().any(|n| n == name));
                let new = parameter(
                    name,
                    "query",
                    required && !param.has_default,
                    property,
                    description.unwrap_or_default(),
                );
                set_parameter(parameters, new);
            }
            return;
        }
        let required = !self.schemas.kinds(Side::Request, &schema).null && !param.has_default;
        remove_null(&mut schema);
        let mut new = parameter("query", "query", required, schema, "");
        if let Some(object) = new.as_object_mut() {
            object.insert("style".to_owned(), "form".into());
            object.insert("explode".to_owned(), true.into());
        }
        set_parameter(parameters, new);
    }

    /// Writes the request body of an operation, `None` when it reads none.
    fn request_body(&mut self, operation: &Operation<'_>) -> Option<Value> {
        let declared = operation.last(|entry| match entry {
            Entry::Body(schema) => Some(*schema),
            _ => None,
        });
        let params = &operation.description.types.params;
        let body = |p: &&ParamInfo| p.metadata.kind == ParamType::Body;
        let whole = params
            .iter()
            .filter(body)
            .find(|p| p.metadata.data.is_none());
        let (schema, required) = if let Some(schema) = declared {
            let schema = self.schemas.write(Side::Request, schema);
            let required = !self.schemas.kinds(Side::Request, &schema).null;
            (schema, required)
        } else if let Some(param) = whole {
            let schema = self.argument(operation, param, "the body of")?;
            let nullable = self.schemas.kinds(Side::Request, &schema).null;
            (schema, !nullable && !param.has_default)
        } else {
            let mut properties = Map::new();
            let mut required = Vec::new();
            for param in params.iter().filter(body) {
                let name = param.metadata.data.as_deref()?;
                let place = format!("the body field `{name}` of");
                let Some(schema) = self.argument(operation, param, &place) else {
                    continue;
                };
                if !self.schemas.kinds(Side::Request, &schema).null && !param.has_default {
                    required.push(Value::from(name));
                }
                properties.insert(name.to_owned(), schema);
            }
            if properties.is_empty() {
                return None;
            }
            let any = !required.is_empty();
            let mut schema = json!({ "type": "object", "properties": properties });
            if let (true, Some(object)) = (any, schema.as_object_mut()) {
                object.insert("required".to_owned(), required.into());
            }
            (schema, any)
        };
        let mut body = json!({ "content": content("application/json", schema) });
        if let (true, Some(object)) = (required, body.as_object_mut()) {
            object.insert("required".to_owned(), true.into());
        }
        Some(body)
    }

    /// Writes the content of a response of a type, and tells whether `null` was taken out of it, which means that
    /// the body can be empty.
    fn response_content(&mut self, schema: SchemaFn) -> (Value, bool) {
        let mut schema = self.schemas.write(Side::Response, schema);
        let kinds = self.schemas.kinds(Side::Response, &schema);
        let nullable = remove_null(&mut schema);
        let media_type = if kinds.scalar && !kinds.structured {
            "text/html"
        } else {
            "application/json"
        };
        (content(media_type, schema), nullable)
    }

    /// Writes the responses of an operation: the one of the returned type, then the declared ones.
    fn responses(&mut self, operation: &Operation<'_>) -> Value {
        let empty = [
            StatusCode::NO_CONTENT,
            StatusCode::RESET_CONTENT,
            StatusCode::NOT_MODIFIED,
        ];
        let status = operation.description.status;
        let replaced = operation.entries.iter().any(|entry| {
            matches!(entry, Entry::Response { status, .. } if status.is_success() || status.is_redirection())
        });
        let returns = operation.description.types.returns;
        let mut description = reason(status);
        let mut default_content = None;
        if empty.contains(&status) || returns == TypeRef::of::<()>() {
        } else if returns == TypeRef::of::<StreamableFile>() {
            let media = [("application/octet-stream".to_owned(), json!({}))];
            default_content = Some(Value::Object(media.into_iter().collect()));
        } else {
            // A declared 2xx or 3xx response replaces a type that has no schema.
            let found = if replaced {
                lookup(
                    returns,
                    &operation.description.types.known,
                    &self.settings.schemas,
                )
            } else {
                self.find(operation, returns, "the answer of")
            };
            if let Some(schema) = found {
                let (content, nullable) = self.response_content(schema);
                if nullable {
                    description = format!("{description}. The body can be empty.");
                }
                default_content = Some(content);
            }
        }
        let mut responses = BTreeMap::from([(status.as_u16(), (description, default_content))]);
        for entry in &operation.entries {
            let Entry::Response {
                status,
                description,
                content: declared,
            } = entry
            else {
                continue;
            };
            let response = responses.entry(status.as_u16()).or_default();
            response.0.clone_from(description);
            let declared = match declared {
                Content::Unsaid | Content::Schema(None) => None,
                Content::Schema(Some(schema)) => Some(self.response_content(*schema).0),
                Content::Media(media_type) => {
                    let media = [(media_type.clone(), json!({}))];
                    Some(Value::Object(media.into_iter().collect()))
                }
            };
            if let Some(declared) = declared.filter(|_| !empty.contains(status)) {
                response.1 = Some(declared);
            }
        }
        let responses = responses
            .into_iter()
            .map(|(status, (description, content))| {
                let mut response = json!({ "description": description });
                if let (Some(content), Some(object)) = (content, response.as_object_mut()) {
                    object.insert("content".to_owned(), content);
                }
                (status.to_string(), response)
            });
        Value::Object(responses.collect())
    }

    /// Returns the security requirements of an operation, `None` when nothing is said. Fails on a scheme that is not
    /// declared.
    fn security(&self, operation: &Operation<'_>) -> Result<Option<Value>, AppError> {
        let mut names: Vec<&str> = self
            .settings
            .requirements
            .iter()
            .map(String::as_str)
            .collect();
        let mut said = !names.is_empty();
        // The controller replaces the requirements of the document, and the route those of the controller.
        let class = operation.description.class.metadata().get(&ENTRIES);
        let handler = operation.description.handler.metadata().get(&ENTRIES);
        for level in [class, handler].into_iter().flatten() {
            let mut own: Option<Vec<&str>> = None;
            for entry in level {
                match entry {
                    Entry::Security(name) => own.get_or_insert_default().push(name),
                    Entry::NoSecurity => own.get_or_insert_default().clear(),
                    _ => {}
                }
            }
            if let Some(own) = own {
                names = own;
                said = true;
            }
        }
        let mut requirements = Vec::new();
        for name in names {
            if !self.settings.schemes.contains_key(name) {
                return Err(error(format!(
                    "`{}` needs the security scheme `{name}`, which is not declared. Add \
                     `DocumentBuilder::add_bearer_auth` or `add_security`",
                    operation.handler()
                )));
            }
            let requirement = [(name.to_owned(), json!([]))].into_iter().collect();
            let requirement = Value::Object(requirement);
            if !requirements.contains(&requirement) {
                requirements.push(requirement);
            }
        }
        Ok(said.then(|| requirements.into()))
    }

    /// Writes one operation object. Fails like [`Writer::parameters`] and [`Writer::security`].
    fn operation(
        &mut self,
        operation: &Operation<'_>,
        template: &Template,
        id: String,
    ) -> Result<Value, AppError> {
        let mut object = Map::new();
        object.insert("operationId".to_owned(), id.into());

        let mut tags: Vec<&str> = Vec::new();
        for entry in &operation.entries {
            if let Entry::Tags(names) = entry {
                for name in names {
                    if !tags.contains(&name.as_str()) {
                        tags.push(name);
                    }
                }
            }
        }
        if tags.is_empty() {
            let class = operation.description.class.name();
            let short = class.strip_suffix("Controller").filter(|s| !s.is_empty());
            tags.push(short.unwrap_or(class));
        }
        object.insert("tags".to_owned(), tags.into());

        let comment = operation.description.types.comment;
        let comment = comment.filter(|_| self.settings.comments);
        let (mut summary, mut description) = comment.map(split_comment).unwrap_or_default();
        if let Some(text) = operation.last(|entry| match entry {
            Entry::Summary(text) => Some(text),
            _ => None,
        }) {
            summary.clone_from(text);
        }
        if let Some(text) = operation.last(|entry| match entry {
            Entry::Description(text) => Some(text),
            _ => None,
        }) {
            description.clone_from(text);
        }
        for (key, text) in [("summary", summary), ("description", description)] {
            if !text.is_empty() {
                object.insert(key.to_owned(), text.into());
            }
        }
        if operation
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Deprecated))
        {
            object.insert("deprecated".to_owned(), true.into());
        }

        let mut parameters = self.parameters(operation, template)?;
        let (named, _) = versions(operation.description.version.as_ref());
        if let (Some(header), Some(version), None, false) = (
            &self.settings.version_header,
            &self.settings.for_version,
            operation.route.pipeline(),
            named.is_empty(),
        ) {
            let schema = json!({ "type": "string", "enum": [version] });
            set_parameter(
                &mut parameters,
                parameter(header, "header", true, schema, ""),
            );
        }
        if !parameters.is_empty() {
            object.insert("parameters".to_owned(), parameters.into());
        }
        if let Some(body) = self.request_body(operation) {
            object.insert("requestBody".to_owned(), body);
        }
        object.insert("responses".to_owned(), self.responses(operation));
        if let Some(security) = self.security(operation)? {
            object.insert("security".to_owned(), security);
        }
        Ok(Value::Object(object))
    }
}

/// Returns the reason phrase of a status, or its number.
fn reason(status: StatusCode) -> String {
    let phrase = status.canonical_reason();
    phrase.map_or_else(|| status.as_str().to_owned(), str::to_owned)
}

/// Orders the keys of every object, so that two runs give the same text even when `serde_json` keeps insertion
/// order.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let ordered: BTreeMap<String, Value> = object.into_iter().collect();
            Value::Object(ordered.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// Writes the document of the routes. Fails when it cannot be correct.
pub(crate) fn build(routes: &[CompiledRoute], config: &DocumentConfig) -> Result<Value, AppError> {
    let settings = &config.0;
    let operations = operations(routes, settings)?;
    let ids = operation_ids(&operations)?;
    let mut writer = Writer {
        settings,
        schemas: Schemas::new(),
        missing: Vec::new(),
    };
    let mut paths = Map::new();
    for (operation, id) in operations.iter().zip(ids) {
        let Some(method) = method_key(operation.route.method()) else {
            continue;
        };
        let template = template(operation.route.path());
        let written = writer.operation(operation, &template, id)?;
        let item = paths.entry(template.path).or_insert_with(|| json!({}));
        if let Some(item) = item.as_object_mut() {
            item.insert(method, written);
        }
    }
    if !writer.missing.is_empty() {
        return Err(error(missing_text(&writer.missing)));
    }

    let mut info = json!({ "title": settings.title, "version": settings.version });
    if let (Some(text), Some(info)) = (&settings.description, info.as_object_mut()) {
        info.insert("description".to_owned(), text.clone().into());
    }
    let schemas = writer.schemas.finish(&mut paths);
    let mut components = Map::new();
    if !schemas.is_empty() {
        components.insert("schemas".to_owned(), Value::Object(schemas));
    }
    if !settings.schemes.is_empty() {
        let schemes = settings.schemes.clone().into_iter().collect();
        components.insert("securitySchemes".to_owned(), Value::Object(schemes));
    }
    let mut document = json!({ "openapi": "3.1.0", "info": info, "paths": paths });
    if let Some(object) = document.as_object_mut() {
        if !components.is_empty() {
            object.insert("components".to_owned(), Value::Object(components));
        }
        let servers = settings.servers.iter().map(|url| json!({ "url": url }));
        let tags = settings.tags.iter();
        let tags = tags.map(|(name, text)| json!({ "name": name, "description": text }));
        for (key, list) in [
            ("servers", servers.collect::<Vec<_>>()),
            ("tags", tags.collect()),
        ] {
            if !list.is_empty() {
                object.insert(key.to_owned(), list.into());
            }
        }
    }
    Ok(sorted(document))
}

/// Writes the message that lists every type without a schema.
fn missing_text(missing: &[(String, String)]) -> String {
    let count = missing.len();
    let types = if count == 1 { "type has" } else { "types have" };
    let lines: Vec<&str> = missing.iter().map(|(_, line)| line.as_str()).collect();
    format!(
        "{count} {types} no schema:\n{}\nAdd `#[derive(JsonSchema)]` to them, or the feature `openapi` of \
         `pravel-validation` if they have `#[dto]`, of `pravel-orm` if \
         they have `#[entity]`, or describe the route with `api_body`, `api_response_of` or \
         `api_exclude`. If they have it already, or one of these \
         features is on, check that `schemars` is version 1, and that a crate with these types or with the controller \
         uses `pravel-openapi`: without either of the two features, write `use pravel_openapi as _;` in the crate of \
         the controller. A controller that is generic over the type needs \
         `DocumentBuilder::add_schema`.",
        lines.join("\n")
    )
}
