//! The files of an expanded tree (C2-N-053 to C2-N-055): the definitions of
//! each file, the file that includes it, and the file of each reference, so a
//! reference looks in its own file first and then outward.

use crate::ast::{Attrs, Document, LinkReferenceDefinition, Node, Pos};
use crate::diagnostic::IncludeSite;
use crate::hash::AddrMap;
use std::collections::HashMap;

/// The address of the node a `Node` points to, which stays put when a list
/// is rebuilt around it.
#[must_use]
pub fn inner(n: &Node<'_>) -> usize {
    match n {
        Node::FootnoteRef(x) => std::ptr::from_ref(&**x).addr(),
        Node::Footnote(x) => std::ptr::from_ref(&**x).addr(),
        Node::Link(x) => std::ptr::from_ref(&**x).addr(),
        Node::Image(x) => std::ptr::from_ref(&**x).addr(),
        Node::Abbreviation(x) => std::ptr::from_ref(&**x).addr(),
        _ => 0,
    }
}

#[derive(Default)]
struct File<'a> {
    id: Option<&'a str>,
    parent: Option<usize>,
    links: HashMap<&'a str, LinkDefinition<'a>>,
    abbrs: HashMap<&'a str, &'a str>,
    notes: HashMap<&'a str, usize>,
    /// The include node that read this file (C2-N-087).
    site: Option<IncludeSite>,
}

/// Fields of the definition selected for a reference in this file. HTML uses
/// the same scoped definition as reference resolution, even after flattening.
#[derive(Clone, Copy)]
pub(crate) struct LinkDefinition<'a> {
    pub href: &'a str,
    pub tooltip: Option<&'a str>,
    pub attrs: Option<&'a Attrs<'a>>,
    pub lang: Option<&'a str>,
    pub pos: Option<Pos>,
    pub file: Option<&'a str>,
}

impl<'a> LinkDefinition<'a> {
    pub(crate) fn new(def: &LinkReferenceDefinition<'a>, file: Option<&'a str>) -> Self {
        Self {
            href: def.href,
            tooltip: def.tooltip,
            attrs: def.attrs,
            lang: def.lang,
            pos: def.pos,
            file,
        }
    }
}

/// The key of `data` by which a transform names the files of the nodes it copied out of them. It numbers the expanded
/// includes of the view in the field [`INCLUDE`], and a copy names a file by that number, 0 for the document.
pub(crate) const COPY_FILE: &str = "carve.copyFile";
/// The number of an include.
pub(crate) const INCLUDE: &str = "include";
/// Marks an include that a transform removed and that only resolves the copies of its file. It is not written.
pub(crate) const RESTORED: &str = "restored";
/// On a definition in such an include, the number of the definition of the view that a transform made of it.
pub(crate) const MOVED: &str = "moved";
/// The file of the node and of what it holds.
pub(crate) const OWN: &str = "own";
/// The file of only what the node holds.
pub(crate) const CONTENT: &str = "content";

/// The number in a field of [`COPY_FILE`].
pub(crate) fn copy_number(data: Option<&serde_json::Value>, field: &str) -> Option<usize> {
    let number = data?.get(COPY_FILE)?.get(field)?.as_u64()?;
    usize::try_from(number).ok()
}

/// Writes the number of a file into a field of [`COPY_FILE`].
pub(crate) fn name_file(data: &mut Option<Box<serde_json::Value>>, field: &str, file: usize) {
    let data = data.get_or_insert_with(|| Box::new(serde_json::Map::new().into()));
    let named = data.as_object_mut().and_then(|data| {
        let named = data
            .entry(COPY_FILE)
            .or_insert_with(|| serde_json::Map::new().into());
        named.as_object_mut()
    });
    if let Some(named) = named {
        named.insert(field.into(), file.into());
    }
}

/// What tells the include of a copy: its [`Node::payload_addr`], or its number in the view. 0 is the document.
#[derive(Clone, Copy)]
enum Source {
    Address(usize),
    Number(usize),
}

/// A copy whose include the walk has not reached: its nodes, the include, and whether they name it themselves.
struct Later<'r, 'a> {
    nodes: &'r [Node<'a>],
    include: Source,
    own: bool,
}

/// The copies of a view that stand before the include of their file.
type Copies<'r, 'a> = Vec<Later<'r, 'a>>;

/// File 0 is the top-level document.
#[derive(Default)]
pub struct Files<'a> {
    list: Vec<File<'a>>,
    of: AddrMap<usize, usize>,
    /// The file of each node with an authored id, by the address of its `pos`.
    ids: AddrMap<usize, usize>,
    /// The `pos` address of every node an included file produced.
    inside: crate::hash::AddrSet<usize>,
    of_pos: AddrMap<usize, usize>,
    sources: HashMap<&'a str, &'a str>,
    /// C2-N-087: each position of an included file and the file that reached it, in document order.
    reaches: Vec<(&'a str, usize, usize, usize)>,
    /// The first definition node at each included destination (C2-N-087).
    first_definitions: HashMap<(&'a str, usize), Pos>,
    /// The file of each expanded include, by the address that stands for it in the side tables of the snippets.
    includes: AddrMap<usize, usize>,
    /// The file of each include that a transform numbered.
    numbered: HashMap<usize, usize>,
    /// C2-N-079: the outermost expanded includes, read under `roundtrip` before the tree is flattened.
    pub(crate) expanded: Vec<crate::include::Place>,
    /// Where the items of each list the include flattening built stand in the tree (C2-A-173).
    pub(crate) flat: crate::snippet::origin::Kept,
    /// The extensions with their slots flattened below the lists that their renderers read.
    pub(crate) placed: crate::hash::AddrSet<usize>,
}

impl<'a> Files<'a> {
    /// Reads the files of `doc`, whose includes are expanded.
    #[must_use]
    pub fn build(doc: &Document<'a>, sources: HashMap<&'a str, &'a str>) -> Self {
        let mut f = Files {
            sources,
            ..Files::default()
        };
        // C2-X-032: the same view of each extension node that resolution visits.
        let _view = super::view::scope();
        let mut copies = Copies::new();
        f.add(&*doc.children, None, None, None, &mut copies);
        while let Some(Later {
            nodes,
            include,
            own,
        }) = copies.pop()
        {
            let file = f.reached(include).unwrap_or(0);
            f.walk(nodes, file, &mut copies, own);
        }
        f
    }

    fn add<'r>(
        &mut self,
        top: &'r [Node<'a>],
        parent: Option<usize>,
        id: Option<&'a str>,
        site: Option<IncludeSite>,
        copies: &mut Copies<'r, 'a>,
    ) {
        let mut file = File {
            id,
            parent,
            site,
            ..File::default()
        };
        for c in top {
            match c {
                Node::LinkReferenceDefinition(d) => {
                    // A shadowed definition can win in a different line selection.
                    let definition = self.definition(d, id);
                    file.links.entry(d.key).or_insert(definition);
                }
                Node::AbbreviationDef(d) => {
                    file.abbrs.entry(d.key).or_insert(d.expansion);
                }
                Node::Footnote(d) => {
                    file.notes.entry(d.key).or_insert(inner(c));
                }
                _ => {}
            }
        }
        let at = self.list.len();
        self.list.push(file);
        self.walk(top, at, copies, false);
    }

    fn definition(
        &mut self,
        node: &LinkReferenceDefinition<'a>,
        id: Option<&'a str>,
    ) -> LinkDefinition<'a> {
        let mut def = LinkDefinition::new(node, id);
        // Line selections can omit a title or attributes without moving the URL.
        if let Some((file, pos)) = id.zip(def.pos) {
            let at = self
                .sources
                .get(file)
                .and_then(|text| text.get(pos.start()..pos.end()))
                .and_then(definition_span);
            if let Some(span) = at {
                let key = (file, pos.start() + span.start);
                def.pos = Some(*self.first_definitions.entry(key).or_insert(pos));
            }
        }
        def
    }

    fn walk<'r>(
        &mut self,
        nodes: &'r [Node<'a>],
        file: usize,
        copies: &mut Copies<'r, 'a>,
        mut deferred_root: bool,
    ) {
        let mut walk = super::walk::Slots::new(nodes, file);
        while let Some((n, mut file)) = walk.next() {
            // C2-N-092: each copy resolves against its definition's file.
            if !deferred_root
                && let Some(include) = copy_number(n.data(), OWN)
                    .map(Source::Number)
                    .or_else(|| crate::snippet::expand::copy_scope(n).map(Source::Address))
            {
                let Some(at) = self.reached(include) else {
                    copies.push(Later {
                        nodes: std::slice::from_ref(n),
                        include,
                        own: true,
                    });
                    continue;
                };
                file = at;
            }
            deferred_root = false;
            self.record(n, file, copies);
            if let Some(include) = copy_number(n.data(), CONTENT).map(Source::Number) {
                match (self.reached(include), n.children()) {
                    (Some(at), _) => file = at,
                    (None, Some(nodes)) => {
                        copies.push(Later {
                            nodes,
                            include,
                            own: false,
                        });
                        continue;
                    }
                    (None, None) => {}
                }
            }
            // C2-N-074: only an unexpanded include has a caption that is read.
            if !matches!(n, Node::Include(i) if i.children.is_some()) {
                walk.descend(n, file);
            }
        }
    }

    /// The file of an include that the walk has reached.
    fn reached(&self, include: Source) -> Option<usize> {
        match include {
            Source::Address(0) | Source::Number(0) => Some(0),
            Source::Address(at) => self.includes.get(&at).copied(),
            Source::Number(number) => self.numbered.get(&number).copied(),
        }
    }

    fn record<'r>(&mut self, n: &'r Node<'a>, file: usize, copies: &mut Copies<'r, 'a>) {
        let id = self.list.get(file).and_then(|f| f.id);
        if let Some((id, p)) = id.zip(n.pos()) {
            self.reaches.push((id, p.start(), p.end(), file));
        }
        if let Node::Include(i) = n {
            if let Some(pos) = &i.pos {
                self.of_pos.insert(std::ptr::from_ref(pos).addr(), file);
            }
            if let Some(children) = i.children.as_deref() {
                let site = i.pos.map(|pos| IncludeSite {
                    file: id.map(str::to_string),
                    line: pos.start_line,
                    column: pos.start_column,
                    start_offset: pos.start(),
                    end_offset: pos.end(),
                });
                let include = crate::snippet::expand::first_twin(n.payload_addr());
                self.includes.entry(include).or_insert(self.list.len());
                if let Some(number) = copy_number(i.data, INCLUDE) {
                    self.numbered.entry(number).or_insert(self.list.len());
                }
                self.add(children, Some(file), i.file, site, copies);
            }
            return;
        }
        if let Some(p) = n.pos() {
            let at = std::ptr::from_ref(p).addr();
            self.of_pos.insert(at, file);
            if n.attrs().is_some_and(|a| a.id.is_some()) {
                self.ids.insert(at, file);
            }
            if file > 0 {
                self.inside.insert(at);
            }
        }
        if matches!(
            n,
            Node::FootnoteRef(_) | Node::Link(_) | Node::Image(_) | Node::Abbreviation(_)
        ) {
            self.of.insert(inner(n), file);
        }
    }

    fn chain<T>(&self, n: &Node<'_>, get: impl Fn(&File<'a>) -> Option<T>) -> Option<T> {
        let mut at = self.of.get(&inner(n)).copied();
        if at.is_none() {
            at = Some(0);
        }
        while let Some(i) = at {
            let file = self.list.get(i)?;
            if let Some(v) = get(file) {
                return Some(v);
            }
            at = file.parent;
        }
        None
    }

    /// C2-N-063: the id of the included file a node with an authored id
    /// stands in, by the address of its `pos`; `None` at the top level.
    #[must_use]
    pub fn file_at(&self, pos: usize) -> Option<&'a str> {
        self.list.get(*self.ids.get(&pos)?)?.id
    }

    /// C2-N-087: the include chain of the file instance at `pos`, outermost first.
    #[must_use]
    pub fn chain_at(&self, pos: usize) -> Vec<IncludeSite> {
        self.chain_of(self.ids.get(&pos).copied())
    }

    /// The included file that owns this exact AST position.
    #[must_use]
    pub fn file_of_pos(&self, pos: &crate::ast::Pos) -> Option<&'a str> {
        self.list
            .get(*self.of_pos.get(&std::ptr::from_ref(pos).addr())?)?
            .id
    }

    /// C2-N-087: the include chain of the first reach of each wanted position, outermost first.
    pub fn included_by<'k>(
        &self,
        wanted: impl Iterator<Item = (&'k str, usize, usize)>,
    ) -> HashMap<(&'k str, usize, usize), Vec<IncludeSite>>
    where
        'a: 'k,
    {
        let mut first: HashMap<(&'k str, usize, usize), Option<usize>> =
            wanted.map(|k| (k, None)).collect();
        if first.is_empty() {
            return HashMap::new();
        }
        for &(id, start, end, file) in &self.reaches {
            if let Some(slot @ None) = first.get_mut(&(id, start, end)) {
                *slot = Some(file);
            }
        }
        first
            .into_iter()
            .map(|(k, at)| (k, self.chain_of(at)))
            .collect()
    }

    fn chain_of(&self, mut at: Option<usize>) -> Vec<IncludeSite> {
        let mut chain = Vec::new();
        while let Some(i) = at.filter(|&i| i > 0) {
            let Some(f) = self.list.get(i) else { break };
            chain.extend(f.site.clone());
            at = f.parent;
        }
        chain.reverse();
        chain
    }

    /// The accepted source texts of expanded included files.
    pub fn sources(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.sources.iter().map(|(id, text)| (*id, *text))
    }

    /// True when an included file produced `n`, whose offsets count in that file.
    #[must_use]
    pub fn included(&self, n: &Node<'_>) -> bool {
        n.pos()
            .is_some_and(|p| self.inside.contains(&std::ptr::from_ref(p).addr()))
    }

    /// C2-N-054: the destination of a link key, own file first, then outward.
    #[must_use]
    pub fn link(&self, n: &Node<'_>, key: &str) -> Option<super::Definition<'a>> {
        self.link_definition(n, key).map(|d| (d.href, d.tooltip))
    }

    /// The scoped definition and its render fields for a link or image.
    #[must_use]
    pub(crate) fn link_definition(&self, n: &Node<'_>, key: &str) -> Option<LinkDefinition<'a>> {
        self.chain(n, |f| f.links.get(key).copied())
    }

    /// C2-N-055: the expansion of an abbreviation.
    #[must_use]
    pub fn abbr(&self, n: &Node<'_>, key: &str) -> Option<&'a str> {
        self.chain(n, |f| f.abbrs.get(key).copied())
    }

    /// C2-N-055: the definition a footnote reference reaches, by [`inner`] address.
    #[must_use]
    pub fn note(&self, n: &Node<'_>, key: &str) -> Option<usize> {
        self.chain(n, |f| f.notes.get(key).copied())
    }
}

/// Skip attribute lines and measure the authored spelling before unescaping.
pub(crate) fn definition_span(raw: &str) -> Option<std::ops::Range<usize>> {
    let mut offset = 0;
    for line in raw.split_inclusive('\n') {
        if let Some((_, after)) = crate::block::shapes::def_label(line, false) {
            let text = line
                .strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line);
            let rest = text.get(after..)?.trim_start_matches(' ');
            let len = rest.find([' ', '\t']).unwrap_or(rest.len());
            let start = offset + text.len() - rest.len();
            return Some(start..start + len);
        }
        offset += line.len();
    }
    None
}
