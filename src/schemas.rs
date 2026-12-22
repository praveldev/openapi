//! The schemas of a document: where they come from, what they allow and what they are called.

use std::{
    any::{Any, TypeId},
    collections::BTreeSet,
};

use pravel::{TypeDescription, TypeRef};
use schemars::{JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value};

/// Where the named schemas are in a document.
const PATH: &str = "/components/schemas";

/// How many `$ref` and unions are followed to see what a schema allows; a recursive type ends here.
const DEPTH: u8 = 8;

/// Writes the schema of one type with a generator of the wanted contract.
pub(crate) type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

/// Returns the [`SchemaFn`] of `T`.
pub(crate) fn schema_fn<T: JsonSchema + 'static>() -> SchemaFn {
    |generator| generator.subschema_for::<T>()
}

/// Answers a [`TypeDescription`] of this crate. Does nothing when `target` belongs to another one.
pub(crate) fn record<T: JsonSchema + 'static>(target: &mut dyn Any) {
    if let Some(slot) = target.downcast_mut::<Option<SchemaFn>>() {
        *slot = Some(schema_fn::<T>());
    }
}

/// The schema of a type that needs no description, for routes written without macros.
fn built_in(id: TypeId) -> Option<SchemaFn> {
    /// Looks `id` up among the listed types.
    macro_rules! find {
        ($($ty:ty),+) => {
            $(if id == TypeId::of::<$ty>() {
                return Some(schema_fn::<$ty>());
            })+
        };
    }
    find!(
        String, bool, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64,
        Value
    );
    None
}

/// Finds the schema of a type: among the descriptions of the route, then those of `add_schema`, then the built-in
/// ones.
pub(crate) fn lookup(
    ty: TypeRef,
    known: &[TypeDescription],
    added: &[(TypeId, SchemaFn)],
) -> Option<SchemaFn> {
    let described = known.iter().filter(|known| known.ty() == ty).find_map(|d| {
        let mut slot: Option<SchemaFn> = None;
        d.describe(&mut slot);
        slot
    });
    described
        .or_else(|| {
            let found = added.iter().find(|(id, _)| *id == ty.id());
            found.map(|(_, schema)| *schema)
        })
        .or_else(|| built_in(ty.id()))
}

/// The two generators of a document: what is read and what is written can differ.
pub(crate) struct Schemas {
    request: SchemaGenerator,
    response: SchemaGenerator,
}

/// Which side of the exchange a schema describes.
#[derive(Clone, Copy)]
pub(crate) enum Side {
    Request,
    Response,
}

/// The JSON types that a schema allows.
#[derive(Clone, Copy, Default)]
pub(crate) struct Kinds {
    pub(crate) null: bool,
    pub(crate) scalar: bool,
    pub(crate) structured: bool,
}

/// Every JSON type, for a schema that does not restrict it.
const ANY: Kinds = Kinds {
    null: true,
    scalar: true,
    structured: true,
};

impl Kinds {
    /// Adds what `other` allows.
    fn or(self, other: Kinds) -> Kinds {
        Kinds {
            null: self.null || other.null,
            scalar: self.scalar || other.scalar,
            structured: self.structured || other.structured,
        }
    }

    /// The kinds of the type named `name` in the `type` keyword.
    fn named(name: &str) -> Kinds {
        Kinds {
            null: name == "null",
            scalar: matches!(name, "string" | "number" | "integer" | "boolean"),
            structured: matches!(name, "object" | "array"),
        }
    }

    /// The kind of one value of `enum` or `const`.
    fn of_value(value: &Value) -> Kinds {
        Kinds {
            null: value.is_null(),
            scalar: value.is_string() || value.is_number() || value.is_boolean(),
            structured: value.is_object() || value.is_array(),
        }
    }
}

impl Schemas {
    /// Creates the generators of OpenAPI 3.1, whose schemas are JSON Schema 2020-12.
    pub(crate) fn new() -> Self {
        let settings = SchemaSettings::draft2020_12().with(|s| s.definitions_path = PATH.into());
        Self {
            request: settings.clone().for_deserialize().into_generator(),
            response: settings.for_serialize().into_generator(),
        }
    }

    /// Returns the generator of one side.
    fn generator(&self, side: Side) -> &SchemaGenerator {
        match side {
            Side::Request => &self.request,
            Side::Response => &self.response,
        }
    }

    /// Writes a schema, adding the named ones it needs.
    pub(crate) fn write(&mut self, side: Side, schema: SchemaFn) -> Value {
        match side {
            Side::Request => schema(&mut self.request).to_value(),
            Side::Response => schema(&mut self.response).to_value(),
        }
    }

    /// Returns the named schema that `schema` is only a reference to, or `schema` itself.
    pub(crate) fn follow<'a>(&'a self, side: Side, schema: &'a Value) -> &'a Value {
        let name = schema
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(ref_name);
        name.and_then(|name| self.generator(side).definitions().get(name))
            .unwrap_or(schema)
    }

    /// Tells which JSON types a schema allows.
    pub(crate) fn kinds(&self, side: Side, schema: &Value) -> Kinds {
        self.kinds_within(side, schema, DEPTH)
    }

    /// [`Schemas::kinds`], following at most `depth` references and unions.
    fn kinds_within(&self, side: Side, schema: &Value, depth: u8) -> Kinds {
        let Some(object) = schema.as_object() else {
            return if schema == &Value::Bool(false) {
                Kinds::default()
            } else {
                ANY
            };
        };
        match object.get("type") {
            Some(Value::String(name)) => return Kinds::named(name),
            Some(Value::Array(names)) => {
                let names = names.iter().filter_map(Value::as_str).map(Kinds::named);
                return names.fold(Kinds::default(), Kinds::or);
            }
            _ => {}
        }
        if let Some(Value::Array(values)) = object.get("enum") {
            let values = values.iter().map(Kinds::of_value);
            return values.fold(Kinds::default(), Kinds::or);
        }
        if let Some(value) = object.get("const") {
            return Kinds::of_value(value);
        }
        let Some(depth) = depth.checked_sub(1) else {
            return ANY;
        };
        if object.contains_key("$ref") {
            let target = self.follow(side, schema);
            return if std::ptr::eq(target, schema) {
                ANY
            } else {
                self.kinds_within(side, target, depth)
            };
        }
        let members = object.get("anyOf").or_else(|| object.get("oneOf"));
        match members.and_then(Value::as_array) {
            Some(members) => {
                let members = members.iter().map(|m| self.kinds_within(side, m, depth));
                members.fold(Kinds::default(), Kinds::or)
            }
            None => ANY,
        }
    }

    /// Merges the named schemas of both sides into `components/schemas`, and renames in the responses of `paths`
    /// the references to those that had to be renamed.
    ///
    /// A response schema whose name has another content in requests is called `<Name>Response`, and so is every
    /// response schema that refers to one of those, directly or not.
    pub(crate) fn finish(mut self, paths: &mut Map<String, Value>) -> Map<String, Value> {
        let mut components = self.request.take_definitions(true);
        let response = self.response.take_definitions(true);
        let mut renamed: BTreeSet<String> = response
            .iter()
            .filter(|(name, schema)| components.get(*name).is_some_and(|other| other != *schema))
            .map(|(name, _)| name.clone())
            .collect();
        loop {
            let more: Vec<String> = response
                .iter()
                .filter(|(name, schema)| !renamed.contains(*name) && refers(schema, &renamed))
                .map(|(name, _)| name.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            renamed.extend(more);
        }
        let mut taken: BTreeSet<String> =
            components.keys().chain(response.keys()).cloned().collect();
        let names: Vec<(String, String)> = renamed
            .into_iter()
            .map(|name| {
                let new = free_name(&format!("{name}Response"), "", &taken);
                taken.insert(new.clone());
                (name, new)
            })
            .collect();
        for (name, mut schema) in response {
            rename_refs(&mut schema, &names);
            let new = names.iter().find(|(old, _)| *old == name);
            components.insert(new.map_or(name, |(_, new)| new.clone()), schema);
        }
        for item in paths.values_mut().filter_map(Value::as_object_mut) {
            for operation in item.values_mut() {
                if let Some(responses) = operation.get_mut("responses") {
                    rename_refs(responses, &names);
                }
            }
        }
        components
    }
}

/// Returns `base`, or `base` with `separator` and the first number from 2 that makes it free.
pub(crate) fn free_name(base: &str, separator: &str, taken: &BTreeSet<String>) -> String {
    let mut name = base.to_owned();
    let mut number = 1_u32;
    while taken.contains(&name) {
        number = number.saturating_add(1);
        name = format!("{base}{separator}{number}");
    }
    name
}

/// Returns the name of the schema that a reference points to.
fn ref_name(reference: &str) -> Option<&str> {
    reference
        .strip_prefix('#')?
        .strip_prefix(PATH)?
        .strip_prefix('/')
}

/// Tells whether a schema refers to one of `names`.
fn refers(schema: &Value, names: &BTreeSet<String>) -> bool {
    match schema {
        Value::Object(object) => object.iter().any(|(key, value)| match value.as_str() {
            Some(text) if key == "$ref" => ref_name(text).is_some_and(|name| names.contains(name)),
            _ => refers(value, names),
        }),
        Value::Array(items) => items.iter().any(|item| refers(item, names)),
        _ => false,
    }
}

/// Rewrites every reference to an old name of `names` into one to the new name.
fn rename_refs(value: &mut Value, names: &[(String, String)]) {
    match value {
        Value::Object(object) => {
            for (key, value) in object.iter_mut() {
                let new = (key == "$ref")
                    .then(|| value.as_str().and_then(ref_name))
                    .flatten()
                    .and_then(|name| names.iter().find(|(old, _)| old == name));
                match new {
                    Some((_, new)) => *value = Value::String(format!("#{PATH}/{new}")),
                    None => rename_refs(value, names),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| rename_refs(item, names)),
        _ => {}
    }
}

/// Takes `null` out of what a schema allows, where it says so itself. Returns whether it did.
pub(crate) fn remove_null(schema: &mut Value) -> bool {
    let Some(object) = schema.as_object_mut() else {
        return false;
    };
    let mut removed = false;
    if let Some(Value::Array(names)) = object.get_mut("type") {
        let before = names.len();
        names.retain(|name| name != "null");
        removed |= names.len() != before;
        if let [only] = names.as_slice() {
            let only = only.clone();
            object.insert("type".to_owned(), only);
        }
    }
    if let Some(Value::Array(values)) = object.get_mut("enum") {
        let before = values.len();
        values.retain(|value| !value.is_null());
        removed |= values.len() != before;
    }
    for union in ["anyOf", "oneOf"] {
        let Some(Value::Array(members)) = object.get_mut(union) else {
            continue;
        };
        let before = members.len();
        members.retain(|member| member.get("type").is_none_or(|name| name != "null"));
        removed |= members.len() != before;
        // A union of one member is that member.
        if let [Value::Object(only)] = members.as_slice()
            && members.len() != before
        {
            let only = only.clone();
            object.remove(union);
            object.extend(only);
        }
    }
    removed
}
