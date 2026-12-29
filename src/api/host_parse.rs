//! Parsing through a [`Carve`] host: the matchers of its extensions and the
//! nodes they claim (C2-X-005).

use super::Value;
use super::error::Error;
use super::record::Entry;
use super::{
    Carve, Input, ParseResult, Tree, claim_opener, extensions, img_fence,
    parse_with_diagnostics_full, re_resolve_claimed, standard,
};
use crate::options::{ParseOptions, RenderOptions};
use crate::parse_paths::duplicates::{self, Duplicates};

impl Carve {
    /// `parse` with the matchers of the enabled standard extensions
    /// (C2-X-005). Without them it is [`parse`](super::parse).
    ///
    /// # Errors
    ///
    /// As [`parse`](super::parse).
    pub fn parse<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &ParseOptions,
    ) -> Result<Tree, Error> {
        let opts = &opts.render_options();
        Ok(self
            .parse_tree_claiming(input.into(), opts)?
            .with_positions(opts.positions))
    }

    /// Keep positions through extension claims even when the caller drops them.
    pub(super) fn parse_tree_claiming(
        &self,
        input: Input<'_>,
        opts: &RenderOptions,
    ) -> Result<Tree, Error> {
        let (mut tree, _) = super::parse_collecting(input, opts, None)?;
        self.claim_parsed(input, opts, &mut tree, &mut Vec::new())?;
        Ok(tree)
    }

    /// `parseWithDiagnostics` with the matchers of the enabled standard
    /// extensions. A claim whose source record cannot be written keeps the
    /// core node and reports `extension-transform-failed` (C2-X-051).
    ///
    /// # Errors
    ///
    /// As [`parse`](super::parse).
    pub fn parse_with_diagnostics<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &ParseOptions,
    ) -> Result<ParseResult, Error> {
        let opts = &opts.render_options();
        let mut parsed = self.parse_claiming(input, opts)?;
        parsed.tree = parsed.tree.with_positions(opts.positions);
        Ok(parsed)
    }

    pub(super) fn parse_claiming<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &RenderOptions,
    ) -> Result<ParseResult, Error> {
        let input = input.into();
        let mut parsed = parse_with_diagnostics_full(input, opts)?;
        let duplicate = |entry: &Entry| entry.code.as_str() == duplicates::CODE;
        let before = (!self.claims_nothing() && parsed.diagnostics.iter().any(duplicate))
            .then(|| Duplicates::of(&parsed.tree.document().in_arena_deep(&crate::Arena::new())));
        self.claim_parsed(input, opts, &mut parsed.tree, &mut parsed.diagnostics)?;
        if let Some(before) = before {
            let arena = crate::Arena::new();
            let moved = before.in_claimed(&parsed.tree.document().in_arena_deep(&arena));
            parsed
                .diagnostics
                .retain_mut(|entry| moved.keep(entry.code.as_str(), &mut entry.path));
        }
        if !self.claims_nothing() {
            remap_includes(&parsed.tree, &mut parsed.diagnostics);
        }
        Ok(parsed)
    }

    pub(super) fn lint_host(extensions: &[super::LintExtension]) -> Result<Self, Error> {
        let mut host = Self::new();
        for ext in extensions {
            if let super::LintExtension::Standard(name) = ext {
                host.enable_standard(*name, false)?;
            }
        }
        Ok(host)
    }

    /// Lint sees the same standard claims as parse, including the matchers
    /// that require source records and cannot use the arena render shortcut.
    pub(crate) fn claim_lint_tree<'a>(
        input: &str,
        opts: &RenderOptions,
        extensions: &[super::LintExtension],
        doc: &crate::ast::Document<'a>,
        files: Option<&crate::resolve::files::Files<'_>>,
        arena: &'a crate::Arena,
        claims: &mut Vec<Entry>,
    ) -> Result<Option<crate::ast::Document<'a>>, Error> {
        let host = Self::lint_host(extensions)?;
        if host.claims_nothing() || !doc.children.iter().any(|node| lint_candidate(&host, node)) {
            return Ok(None);
        }
        let mut tree = Tree::lazy_view(doc.owned_deep(arena), None);
        if let Some(files) = files {
            tree.sources = files
                .sources()
                .map(|(id, text)| (id.to_owned(), text.to_owned()))
                .collect();
        }
        host.claim_parsed(input.into(), opts, &mut tree, claims)?;
        Ok(Some(tree.into_document().in_arena_deep(arena)))
    }

    fn claim_parsed(
        &self,
        input: Input<'_>,
        opts: &RenderOptions,
        tree: &mut Tree,
        diagnostics: &mut Vec<Entry>,
    ) -> Result<(), Error> {
        if !self.may_claim(tree) {
            return Ok(());
        }
        let opener = |file: Option<&str>, at: usize| claim_opener(&tree.sources, input, file, at);
        if self.standard.is_empty() && tree.sources.is_empty() {
            let claimed = tree.document.with_mut(|document| {
                self.matchers
                    .apply_owned(document, &opener, &|name| self.extensions.declaration(name))
            })?;
            re_resolve_claimed(tree, opts)?;
            diagnostics.extend(claimed);
            return Ok(());
        }
        let mut value = tree.value()?;
        // C2-X-005: outer nodes first, so a tabs div is claimed before its content, and one in a div that a
        // matcher names is claimed after that div.
        let left = std::cell::Cell::new(false);
        let mut failed = self.claim_standard_tabs(&mut value, &opener, &|name| {
            let mut names = self.matchers.names(extensions::Form::Div);
            let named = names.any(|n| n == name);
            left.set(left.get() || named);
            named
        });
        let claimed = if self.matchers.is_empty() {
            Vec::new()
        } else {
            self.matchers.apply(&mut value, &opener, &|name| {
                self.extensions.declaration(name)
            })
        };
        // A claimed body keeps its inline and fence candidates core in the fallback and claims them in the slots.
        if left.get() {
            failed = self.claim_standard_tabs(&mut value, &opener, &|_| false);
        }
        failed.extend(self.claim_standard(&mut value));
        let top = tree.top.take();
        // The standard claims are engine code and each host claim was read
        // back on its own (C2-X-031), so the rest of the tree needs no checks.
        let sources = std::mem::take(&mut tree.sources);
        *tree = Tree::trusted(value, top)?;
        re_resolve_claimed(tree, opts)?;
        diagnostics.extend(claimed);
        diagnostics.extend(failed.into_iter().map(failed_claim));
        tree.sources = sources;
        Ok(())
    }

    /// Whether no matcher of the host can claim a node of any tree.
    pub(super) fn claims_nothing(&self) -> bool {
        let forms = [
            extensions::Form::Div,
            extensions::Form::Inline,
            extensions::Form::Leaf,
        ];
        !(self.standard.tabs || forms.into_iter().any(|f| self.matchers.has_form(f)))
            && self.standard.inline_matchers().is_empty()
            && self.standard.fence_matchers().is_empty()
            && self
                .matchers
                .names(extensions::Form::Fence)
                .next()
                .is_none()
    }

    /// Whether the tree holds a node of a type an enabled claim reads, so the
    /// JSON pass of the claims can change it.
    pub(super) fn may_claim(&self, tree: &Tree) -> bool {
        #[derive(PartialEq)]
        enum Seen {
            Nothing,
            Claimable,
            FreeJson,
        }
        fn walk(
            node: &crate::ast::owned::Node,
            hit: &dyn Fn(&crate::ast::owned::Node) -> bool,
            seen: &mut Seen,
            depth: usize,
        ) {
            if *seen != Seen::Nothing {
                return;
            }
            if depth > crate::resolve::WALK_CAP || node.has_json() {
                *seen = Seen::FreeJson;
            } else if hit(node) {
                *seen = Seen::Claimable;
            } else {
                node.for_each_child(&mut |child| walk(child, hit, seen, depth + 1));
            }
        }
        if self.claims_nothing() {
            return false;
        }
        let div = self.standard.tabs || self.matchers.has_form(extensions::Form::Div);
        let inline = !self.standard.inline_matchers().is_empty()
            || self.matchers.has_form(extensions::Form::Inline);
        let fences = self.standard.fence_matchers();
        let fence = |name: &str| {
            fences.iter().any(|(n, _)| *n == name)
                || self
                    .matchers
                    .names(extensions::Form::Fence)
                    .any(|n| n == name)
        };
        let leaf = self.matchers.has_form(extensions::Form::Leaf);
        let hit = |node: &crate::ast::owned::Node| claimable(node, [div, inline, leaf], &fence);
        // The claims also walk free JSON values, which only the wire form shows.
        let doc = tree.document();
        let mut seen = if doc.data.is_some()
            || doc.metadata.is_some()
            || doc.extensions.is_some()
            || doc.resources.is_some()
        {
            Seen::FreeJson
        } else {
            Seen::Nothing
        };
        for node in &doc.children {
            walk(node, &hit, &mut seen, 1);
        }
        match seen {
            Seen::Nothing => return false,
            Seen::Claimable => return true,
            Seen::FreeJson => {}
        }
        self.claimable_in_json(tree.json())
    }

    /// [`Self::may_claim`] read from the wire form of the tree.
    pub(super) fn claimable_in_json(&self, json: &str) -> bool {
        let div = self.standard.tabs || self.matchers.has_form(extensions::Form::Div);
        let inline = !self.standard.inline_matchers().is_empty()
            || self.matchers.has_form(extensions::Form::Inline);
        // A fence is claimed by its language, the `syntax` of the code block.
        let syntax = |name: &str| json.contains(&format!(r#""syntax":{}"#, Value::from(name)));
        let fence = self
            .standard
            .fence_matchers()
            .iter()
            .any(|(name, _)| syntax(name))
            || self.matchers.names(extensions::Form::Fence).any(syntax);
        (div && json.contains(r#""type":"div""#))
            || fence
            || (inline && json.contains(r#""type":"inline_extension""#))
            || (self.matchers.has_form(extensions::Form::Leaf)
                && json.contains(r#""type":"leaf_extension""#))
    }

    /// The standard tabs claim; returns `carve.tabs` when its claim source
    /// could not be written (C2-X-051).
    fn claim_standard_tabs(
        &self,
        value: &mut Value,
        opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
        outer: &dyn Fn(&str) -> bool,
    ) -> Vec<&'static str> {
        if self.standard.tabs && !standard::claim_tabs(value, opener, outer, &self.matchers) {
            vec!["carve.tabs"]
        } else {
            Vec::new()
        }
    }

    /// The standard inline and fence claims; returns the extensions whose
    /// claim source could not be written (C2-X-051).
    fn claim_standard(&self, value: &mut Value) -> Vec<&'static str> {
        let mut failed = Vec::new();
        let matchers: Vec<_> = self
            .standard
            .inline_matchers()
            .into_iter()
            .filter(|(source, _)| {
                !self
                    .matchers
                    .names(extensions::Form::Inline)
                    .any(|name| name == *source)
            })
            .collect();
        if !matchers.is_empty() {
            failed.extend(standard::claim_inline(value, &matchers));
        }
        let fences = self.standard.fence_matchers();
        if !fences.is_empty() {
            let claimed = img_fence::claim(value, &fences);
            let declared: Vec<(&str, Value)> = claimed
                .into_iter()
                .map(|n| (n, serde_json::json!([])))
                .collect();
            if !declared.is_empty() {
                standard::declare_names(value, &declared);
            }
        }
        failed
    }
}

/// C2-H-024: a heading an early claim copied into a slot was never given its
/// document-wide id; `None` sends the render to the general path, which
/// claims the resolved tree instead.
pub(super) fn early_slots_resolved(
    early_claims: bool,
    claimed: Result<&(Vec<Entry>, bool), &Error>,
    doc: &crate::ast::Document<'_>,
) -> Option<()> {
    let changed = early_claims && claimed.is_ok_and(|(_, changed)| *changed);
    (!changed || !doc.children.iter().any(slot_holds_heading)).then_some(())
}

/// Whether a block extension at or below `node` holds a heading in a slot.
pub(super) fn slot_holds_heading(node: &crate::ast::Node<'_>) -> bool {
    fn heading(node: &crate::ast::Node<'_>) -> bool {
        let mut found = matches!(node, crate::ast::Node::Heading(_)) || in_slots(node);
        node.for_each_child(&mut |child| found = found || heading(child));
        found
    }
    fn in_slots(node: &crate::ast::Node<'_>) -> bool {
        let slots = match node {
            crate::ast::Node::BlockExtension(e) => e.slots.as_deref(),
            crate::ast::Node::InlineExtension(e) => e.slots.as_deref(),
            _ => None,
        };
        slots
            .into_iter()
            .flatten()
            .flat_map(|slot| &*slot.nodes)
            .any(heading)
    }
    if let crate::ast::Node::BlockExtension(_) = node
        && in_slots(node)
    {
        return true;
    }
    let mut found = false;
    node.for_each_child(&mut |child| found = found || slot_holds_heading(child));
    found
}

/// Whether a claim the host enables reads `node`: the div, inline and leaf
/// switches in that order, and the fence test of a code block's language.
pub(super) fn claimable(
    node: &crate::ast::owned::Node,
    [div, inline, leaf]: [bool; 3],
    fence: &dyn Fn(&str) -> bool,
) -> bool {
    match node {
        crate::ast::owned::Node::Div(_) => div,
        crate::ast::owned::Node::InlineExtension(_) => inline,
        crate::ast::owned::Node::LeafExtension(_) => leaf,
        crate::ast::owned::Node::CodeBlock(c) => {
            c.syntax.as_ref().is_some_and(|s| fence(s.as_str()))
        }
        _ => false,
    }
}

fn failed_claim(name: &str) -> Entry {
    Entry {
        code: "extension-transform-failed".into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: format!(
            "The extension {name} could not write its claim source; the core node was retained"
        ),
        path: None,
        range: None,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
        holds_fallback: false,
    }
}

fn remap_includes(tree: &Tree, diagnostics: &mut [Entry]) {
    use crate::parse_paths::IncludePaths;
    let paths = std::cell::OnceCell::new();
    for entry in diagnostics {
        if entry.code.as_str() == duplicates::CODE {
            continue;
        }
        let Some(range) = entry.range else { continue };
        let Some(path) = entry.path.as_mut() else {
            continue;
        };
        if !IncludePaths::is_failure(entry.code.as_str()) {
            IncludePaths::owned_owner(&tree.document().children, path);
            continue;
        }
        let index = paths.get_or_init(|| IncludePaths::for_owned(&tree.document().children));
        let sites = entry
            .included_by
            .iter()
            .map(|s| s.range.start_offset..s.range.end_offset);
        entry.path = index.lookup(sites, range.start_offset..range.end_offset);
    }
}

/// Only these core forms can be claimed by an extension matcher.
fn lint_candidate(host: &Carve, node: &crate::ast::Node<'_>) -> bool {
    use crate::ast::Node;
    use extensions::Form;
    let matches = match node {
        Node::Div(_) => host.standard.tabs || host.matchers.has_form(Form::Div),
        Node::LeafExtension(_) => host.matchers.has_form(Form::Leaf),
        Node::InlineExtension(_) => {
            host.matchers.has_form(Form::Inline) || !host.standard.inline_matchers().is_empty()
        }
        Node::CodeBlock(_) => {
            host.matchers.has_form(Form::Fence) || !host.standard.fence_matchers().is_empty()
        }
        _ => false,
    };
    matches || lint_descendants(host, node)
}

fn lint_descendants(host: &Carve, node: &crate::ast::Node<'_>) -> bool {
    use crate::ast::Node;
    if matches!(node, Node::Text(_)) {
        return false;
    }
    let mut found = false;
    node.for_each_child(&mut |child| found = found || lint_candidate(host, child));
    found
}
