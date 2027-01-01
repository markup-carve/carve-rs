//! A hash per node that is equal where the JSON of two nodes is equal, except for the `data` of an include, in which a
//! transform numbers it. The child lists of a node keep their hash for the parent, so a whole tree takes one pass.

use super::{AddrMap, Node};
use crate::hash::AddrSet;
use crate::resolve::order::{addr, all_slots};
use serde::de::value::Error;
use serde::ser::{self, Serialize};
use std::any::type_name;
use std::cell::RefCell;
use std::hash::{BuildHasher, RandomState};

/// The hashes of the nodes of a view, by the address of each node.
pub(super) struct Fingerprints<'s> {
    state: &'s RandomState,
    nodes: AddrMap<usize, u64>,
    /// The hashes of the child lists, by the address of the list or of the field that holds it.
    lists: RefCell<AddrMap<usize, u64>>,
    /// The addresses of the fields that no hash takes in.
    unread: AddrSet<usize>,
}

impl<'s> Fingerprints<'s> {
    /// The hash of every node in `nodes` and below, children first.
    pub(super) fn of(nodes: &[Node<'_>], state: &'s RandomState) -> Self {
        let mut prints = Self {
            state,
            nodes: AddrMap::default(),
            lists: RefCell::default(),
            unread: AddrSet::default(),
        };
        // Each node waits twice: for what it holds, then for its own hash.
        let mut open: Vec<_> = nodes.iter().rev().map(|n| (n, false)).collect();
        while let Some((n, held)) = open.pop() {
            if held {
                prints.add(n);
                continue;
            }
            open.push((n, true));
            if let Node::Include(inc) = n {
                let children = inc.children.as_deref().unwrap_or_default();
                open.extend(children.iter().map(|c| (c, false)));
            } else {
                open.extend(all_slots(n).map(|c| (c, false)));
            }
        }
        prints
    }

    pub(super) fn get(&self, n: &Node<'_>) -> Option<u64> {
        self.nodes.get(&addr(n)).copied()
    }

    fn add(&mut self, n: &Node<'_>) {
        if let Node::Include(inc) = n
            && inc.data.is_some()
        {
            self.unread.insert(std::ptr::from_ref(&inc.data).addr());
        }
        if let Ok(hash) = n.serialize(Print(self)) {
            self.nodes.insert(addr(n), hash);
        }
    }
}

/// Serializes one value to its hash.
#[derive(Clone, Copy)]
struct Print<'p, 's>(&'p Fingerprints<'s>);

impl Print<'_, '_> {
    /// The hash of a scalar or a finished container, apart by its JSON kind.
    fn hash(self, kind: char, value: impl std::hash::Hash) -> u64 {
        #[cfg(test)]
        tests::HASHES.set(tests::HASHES.get() + 1);
        self.0.state.hash_one((kind, value))
    }

    fn field<T: Serialize + ?Sized>(self, value: &T) -> Result<u64, Error> {
        // By type: another field may be a temporary, whose address comes again.
        let lists = [
            type_name::<[Node<'_>]>(),
            type_name::<&mut [Node<'_>]>(),
            type_name::<Option<&mut [Node<'_>]>>(),
        ];
        // An empty list may have the address of another one.
        if size_of_val(value) == 0 || !lists.contains(&type_name::<T>()) {
            return value.serialize(self);
        }
        let at = std::ptr::from_ref(value).cast::<()>().addr();
        if let Some(hash) = self.0.lists.borrow().get(&at) {
            return Ok(*hash);
        }
        let hash = value.serialize(self)?;
        self.0.lists.borrow_mut().insert(at, hash);
        Ok(hash)
    }
}

/// The hash of a list or an object while its items arrive.
struct Fold<'p, 's> {
    print: Print<'p, 's>,
    /// The hash of the items; an object adds its entries up, so their order is free.
    items: u64,
    key: u64,
    variant: Option<&'static str>,
}

impl<'p, 's> Fold<'p, 's> {
    const fn new(print: Print<'p, 's>, variant: Option<&'static str>) -> Self {
        Self {
            print,
            items: 0,
            key: 0,
            variant,
        }
    }

    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.items = self
            .print
            .hash('i', (self.items, value.serialize(self.print)?));
        Ok(())
    }

    fn entry<T: Serialize + ?Sized>(
        &mut self,
        key: u64,
        value: &T,
    ) -> Result<(), Error> {
        let at = std::ptr::from_ref(value).cast::<()>().addr();
        if type_name::<T>() == type_name::<Option<&serde_json::Value>>() && self.print.0.unread.contains(&at) {
            return Ok(());
        }
        let entry = self.print.hash('e', (key, self.print.field(value)?));
        self.items = self.items.wrapping_add(entry);
        Ok(())
    }

    fn finish(self, kind: char) -> u64 {
        let hash = self.print.hash(kind, self.items);
        self.variant
            .map_or(hash, |name| self.print.hash('v', (name, hash)))
    }
}

macro_rules! scalars {
    ($($name:ident: $ty:ty as $kind:literal => $to:expr;)*) => {
        $(fn $name(self, v: $ty) -> Result<u64, Error> {
            Ok(self.hash($kind, $to(v)))
        })*
    };
}

impl<'p, 's> ser::Serializer for Print<'p, 's> {
    type Ok = u64;
    type Error = Error;
    type SerializeSeq = Fold<'p, 's>;
    type SerializeTuple = Fold<'p, 's>;
    type SerializeTupleStruct = Fold<'p, 's>;
    type SerializeTupleVariant = Fold<'p, 's>;
    type SerializeMap = Fold<'p, 's>;
    type SerializeStruct = Fold<'p, 's>;
    type SerializeStructVariant = Fold<'p, 's>;

    scalars! {
        serialize_bool: bool as 'b' => bool::from;
        serialize_i8: i8 as 'n' => i128::from;
        serialize_i16: i16 as 'n' => i128::from;
        serialize_i32: i32 as 'n' => i128::from;
        serialize_i64: i64 as 'n' => i128::from;
        serialize_u8: u8 as 'n' => i128::from;
        serialize_u16: u16 as 'n' => i128::from;
        serialize_u32: u32 as 'n' => i128::from;
        serialize_u64: u64 as 'n' => i128::from;
        serialize_f32: f32 as 'f' => |v| f64::from(v).to_bits();
        serialize_f64: f64 as 'f' => f64::to_bits;
        serialize_char: char as 's' => |v: char| v.to_string();
    }

    fn serialize_str(self, v: &str) -> Result<u64, Error> {
        Ok(self.hash('s', v))
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<u64, Error> {
        Ok(self.hash('y', v))
    }

    fn serialize_none(self) -> Result<u64, Error> {
        self.serialize_unit()
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<u64, Error> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<u64, Error> {
        Ok(self.hash('0', ()))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<u64, Error> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
    ) -> Result<u64, Error> {
        self.serialize_str(name)
    }
    /// A list from [`crate::ast::deep::serialize_children`], or another value.
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<u64, Error> {
        self.field(value)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        value: &T,
    ) -> Result<u64, Error> {
        Ok(self.hash('v', (name, value.serialize(self)?)))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, None))
    }
    fn serialize_tuple(self, _: usize) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, None))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, None))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, Some(name)))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, None))
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, None))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Fold<'p, 's>, Error> {
        Ok(Fold::new(self, Some(name)))
    }
}

macro_rules! lists {
    ($($trait:ident::$method:ident)*) => {
        $(impl ser::$trait for Fold<'_, '_> {
            type Ok = u64;
            type Error = Error;
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
                self.item(value)
            }
            fn end(self) -> Result<u64, Error> {
                Ok(self.finish('l'))
            }
        })*
    };
}

macro_rules! objects {
    ($($trait:ident)*) => {
        $(impl ser::$trait for Fold<'_, '_> {
            type Ok = u64;
            type Error = Error;
            fn serialize_field<T: Serialize + ?Sized>(
                &mut self,
                key: &'static str,
                value: &T,
            ) -> Result<(), Error> {
                self.entry(key.serialize(self.print)?, value)
            }
            fn end(self) -> Result<u64, Error> {
                Ok(self.finish('o'))
            }
        })*
    };
}

lists! {
    SerializeSeq::serialize_element
    SerializeTuple::serialize_element
    SerializeTupleStruct::serialize_field
    SerializeTupleVariant::serialize_field
}
objects! { SerializeStruct SerializeStructVariant }

impl ser::SerializeMap for Fold<'_, '_> {
    type Ok = u64;
    type Error = Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.key = key.serialize(self.print)?;
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.entry(self.key, value)
    }
    fn end(self) -> Result<u64, Error> {
        Ok(self.finish('o'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        pub(super) static HASHES: Cell<usize> = const { Cell::new(0) };
    }

    const SOURCE: &str = "# A {#a}\n\n[A][] and [A][] ![b](c){k=v} ==[x]{.y}==[^n]\n\n[^n]: Note\n\n\
        ::: note [T]\n- a\n- a\n\n  b\n:::\n\n|= H |\n| 1 |\n^ Cap\n\n:index[t] $`x`\n";

    /// The hash and the JSON of every node.
    fn seen(nodes: &[Node<'_>], state: &RandomState) -> Vec<(u64, serde_json::Value)> {
        fn walk(n: &Node<'_>, prints: &Fingerprints<'_>, out: &mut Vec<(u64, serde_json::Value)>) {
            if let (Some(print), Ok(json)) = (prints.get(n), serde_json::to_value(n)) {
                out.push((print, json));
            }
            all_slots(n).for_each(|c| walk(c, prints, out));
        }
        let prints = Fingerprints::of(nodes, state);
        let mut out = Vec::new();
        for n in nodes {
            walk(n, &prints, &mut out);
        }
        out
    }

    #[test]
    fn a_fingerprint_is_equal_where_the_json_is() -> Result<(), crate::RenderError> {
        let state = RandomState::new();
        let (left, right) = (crate::Arena::new(), crate::Arena::new());
        let left = seen(crate::engine::parse_in(SOURCE, &left)?.children, &state);
        let right = seen(crate::engine::parse_in(SOURCE, &right)?.children, &state);
        assert!(left.len() > 20);
        for (print, json) in &left {
            for (other, value) in &right {
                assert_eq!(print == other, json == value, "{json} and {value}");
            }
        }
        Ok(())
    }

    #[test]
    fn an_empty_list_at_the_address_of_another_has_its_own_hash() -> Result<(), Error> {
        let arena = crate::Arena::new();
        let nodes = arena.one(Node::SoftBreak(arena.alloc(crate::ast::SoftBreak::default())));
        let state = RandomState::new();
        let prints = Fingerprints::of(&[], &state);
        let none: &[Node<'_>] = nodes.get(..0).unwrap_or_default();
        assert_eq!(none.as_ptr(), nodes.as_ptr());
        let hash = Print(&prints).field(&*nodes)?;
        assert_ne!(Print(&prints).field(none)?, hash);
        Ok(())
    }

    /// The hashes one pass over the tree of `source` takes.
    fn hashes(source: &str) -> Result<usize, crate::RenderError> {
        let arena = crate::Arena::new();
        let doc = crate::engine::parse_in(source, &arena)?;
        HASHES.set(0);
        let _ = Fingerprints::of(doc.children, &RandomState::new());
        Ok(HASHES.get())
    }

    /// carve-rs#6484: a node hashed again for each node around it takes four times the hashes.
    #[test]
    fn twice_the_depth_takes_twice_the_hashes() -> Result<(), crate::RenderError> {
        let shapes: [fn(usize) -> String; 5] = [
            |n| format!("{}a{}\n", "[".repeat(n), "]{.x}".repeat(n)),
            |n| format!("{}a{}\n", "[".repeat(n), "^[b]]{.x}".repeat(n)),
            |n| format!("{}a\n", "> ".repeat(n)),
            |n| format!("{}a\n", "- ".repeat(n)),
            |n| format!("{}a{}\n", ":x[".repeat(n), "]".repeat(n)),
        ];
        for (at, shape) in shapes.iter().enumerate() {
            let (half, whole) = (hashes(&shape(40))?, hashes(&shape(80))?);
            assert!(half > 200, "shape {at}: {half}");
            assert!(whole * 10 < half * 23, "shape {at}: {half} and {whole}");
        }
        Ok(())
    }

    #[test]
    fn the_number_of_an_include_changes_no_hash() {
        let state = RandomState::new();
        let print = |data: Option<&serde_json::Value>, path| {
            let arena = crate::Arena::new();
            let include = crate::ast::Include {
                children: Some(&mut []),
                data,
                path,
                ..Default::default()
            };
            let nodes = arena.one(Node::Include(arena.alloc(include)));
            let prints = Fingerprints::of(nodes, &state);
            nodes.first().and_then(|n| prints.get(n))
        };
        let data = serde_json::json!({"carve.copyFile": {"include": 1}});
        assert!(print(None, "a").is_some());
        assert_eq!(print(Some(&data), "a"), print(None, "a"));
        assert_ne!(print(None, "b"), print(None, "a"));
    }
}
