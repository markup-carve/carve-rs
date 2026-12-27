use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::ast::owned::{ExtensionSlots, Node, Str};
use crate::ast::{ImageTargetKind, LinkTargetKind};

mod directory_html;
use directory_html::html_urls;

type LinkIds = HashMap<String, HashSet<String>>;
type LinkAliases = HashMap<String, HashMap<String, Option<String>>>;

fn decode_url(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = bytes.get(index + 1..index + 3)?;
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            let digits = std::str::from_utf8(hex).ok()?;
            decoded.push(u8::from_str_radix(digits, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

fn mapped_path(source: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = source.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    let mut mapped = parts.join("/");
    if path.ends_with('/') {
        mapped.push('/');
    }
    Some(mapped)
}

fn encode_fragment(value: &str) -> String {
    let mut result = String::new();
    for ch in value.chars() {
        if ch.is_whitespace()
            || ch.is_control()
            || matches!(ch, '"' | '<' | '>' | '\\' | '`' | '^' | '{' | '|' | '}')
        {
            let mut buffer = [0; 4];
            for byte in ch.encode_utf8(&mut buffer).bytes() {
                use std::fmt::Write;
                let _ = write!(result, "%{byte:02X}");
            }
        } else {
            result.push(ch);
        }
    }
    result
}

/// The parser percent-encodes a non-ASCII destination; the report names the characters the author wrote.
fn authored_fragment(raw: &str) -> String {
    let mut parts = raw.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        match part
            .get(..2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            Some(byte) if !byte.is_ascii() => {
                bytes.push(byte);
                bytes.extend_from_slice(&part.as_bytes()[2..]);
            }
            _ => {
                bytes.push(b'%');
                bytes.extend_from_slice(part.as_bytes());
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| raw.to_string())
}

/// A fragment rewritten to its heading id's case: the fragment as written, and as rewritten.
type Recased = Option<(String, String)>;

/// What a link of an imported file may name.
struct Targets {
    sources: HashSet<String>,
    outputs: HashSet<String>,
    ids: LinkIds,
    aliases: LinkAliases,
}

impl Targets {
    /// Whether the output has the file `mapped`, and a renamed one comes from `target`.
    fn has_output(&self, mapped: &str, target: &str) -> bool {
        self.outputs.contains(mapped) && (mapped == target || self.sources.contains(target))
    }
}

#[allow(clippy::too_many_lines)]
fn inspect_link(
    destination: &str,
    source: &str,
    targets: &Targets,
) -> Option<(String, Value, Recased)> {
    if external_destination(destination) {
        return None;
    }
    if destination.starts_with('/') {
        return Some((
            destination.to_string(),
            json!({"target": destination, "status": "unresolved", "reason": "site-root path needs route mapping"}),
            None,
        ));
    }
    let (before_fragment, raw_fragment) = destination
        .split_once('#')
        .map_or((destination, None), |(before, fragment)| {
            (before, Some(fragment))
        });
    let (raw_path, query) = before_fragment
        .split_once('?')
        .map_or((before_fragment, ""), |(path, _)| {
            (path, &before_fragment[path.len()..])
        });
    let failure = |reason: &str| {
        (
            destination.to_string(),
            json!({"target": destination, "status": "unresolved", "reason": reason}),
            None,
        )
    };
    let Some(path) = decode_url(raw_path) else {
        return Some(failure("invalid URL encoding"));
    };
    let Some(fragment) = raw_fragment.map_or(Some(String::new()), decode_url) else {
        return Some(failure("invalid URL encoding"));
    };
    let Some(target) = (if path.is_empty() {
        Some(source.to_string())
    } else {
        mapped_path(source, &path)
    }) else {
        return Some(failure("outside source directory"));
    };
    let mapped = mapped_output(&target);
    if !targets.has_output(&mapped, &target) {
        return Some(failure("target missing from output"));
    }
    if !fragment.is_empty() && !targets.ids.contains_key(&mapped) {
        return Some(failure("asset fragment needs site check"));
    }
    let resolved = resolved_fragment(&mapped, &fragment, &targets.ids, &targets.aliases);
    if !fragment.is_empty() && resolved.is_none() {
        return Some(failure("fragment missing from target"));
    }
    if needs_manual_extension_rewrite(&mapped, &target, &path, raw_path) {
        return Some(failure("encoded extension needs manual rewrite"));
    }
    let new_path = rewritten_path(raw_path, &path, &mapped, &target);
    let recased = raw_fragment
        .zip(resolved)
        .filter(|(_, id)| !fragment.is_empty() && *id != fragment)
        .map(|(raw, id)| (authored_fragment(raw), encode_fragment(id)));
    let href = format!(
        "{new_path}{query}{}",
        raw_fragment.map_or(String::new(), |raw| format!(
            "#{}",
            recased.as_ref().map_or(raw, |(_, to)| to.as_str())
        ))
    );
    let status = if href == destination {
        "valid"
    } else {
        "rewritten"
    };
    Some((
        href,
        json!({"target": destination, "status": status}),
        recased,
    ))
}

fn external_destination(destination: &str) -> bool {
    destination.starts_with("//")
        || destination.split(':').next().is_some_and(|prefix| {
            prefix
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
                && destination.contains(':')
        })
}

fn mapped_output(target: &str) -> String {
    if target.to_ascii_lowercase().ends_with(".markdown") {
        format!("{}.crv", &target[..target.len() - 9])
    } else if target.to_ascii_lowercase().ends_with(".md") {
        format!("{}.crv", &target[..target.len() - 3])
    } else {
        target.to_string()
    }
}

fn rewritten_path(raw_path: &str, path: &str, mapped: &str, target: &str) -> String {
    if mapped == target || path.is_empty() {
        raw_path.to_string()
    } else if raw_path.to_ascii_lowercase().ends_with(".markdown") {
        format!("{}.crv", &raw_path[..raw_path.len() - 9])
    } else {
        format!("{}.crv", &raw_path[..raw_path.len() - 3])
    }
}

fn resolved_fragment<'a>(
    mapped: &str,
    fragment: &'a str,
    ids: &HashMap<String, HashSet<String>>,
    aliases: &'a HashMap<String, HashMap<String, Option<String>>>,
) -> Option<&'a str> {
    if ids.get(mapped).is_some_and(|ids| ids.contains(fragment)) {
        Some(fragment)
    } else {
        aliases
            .get(mapped)
            .and_then(|map| map.get(&fragment.to_lowercase()))
            .and_then(Option::as_deref)
    }
}

fn needs_manual_extension_rewrite(mapped: &str, target: &str, path: &str, raw_path: &str) -> bool {
    mapped != target
        && !path.is_empty()
        && !raw_path.to_ascii_lowercase().ends_with(".md")
        && !raw_path.to_ascii_lowercase().ends_with(".markdown")
}

fn check_links(
    temporary: &Path,
    files: &mut [Value],
    assets: &[String],
    trees: &HashMap<String, crate::api::Tree>,
) -> Result<HashSet<String>, String> {
    let outputs: HashSet<String> = files
        .iter()
        .filter_map(|f| f["output"].as_str().map(str::to_owned))
        .chain(assets.iter().cloned())
        .collect();
    let (ids, aliases) = collect_html_ids(files, trees)?;
    let targets = Targets {
        sources: files
            .iter()
            .filter_map(|f| f["source"].as_str().map(str::to_owned))
            .collect(),
        outputs,
        ids,
        aliases,
    };
    let host = crate::api::Carve::new();
    let mut broken = HashSet::new();
    for file in files.iter_mut() {
        let source = file["source"]
            .as_str()
            .ok_or("invalid source name")?
            .to_owned();
        let output = file["output"]
            .as_str()
            .ok_or("invalid output name")?
            .to_owned();
        let path = temporary.join(&output);
        let tree = trees.get(&output).ok_or("missing imported tree")?;
        let mut document = tree.document().clone();
        let mut pass = LinkPass {
            source: &source,
            targets: &targets,
            links: Vec::new(),
            changed: false,
            recased: false,
        };
        for node in &mut document.children {
            pass.visit(node);
        }
        let LinkPass {
            links,
            changed,
            recased,
            ..
        } = pass;
        if recased && let Some(diagnostics) = file["diagnostics"].as_array_mut() {
            let value: Value =
                serde_json::from_str(&crate::api::encode_tree(tree)).map_err(|e| e.to_string())?;
            let mut pass = FragmentPass {
                source: &source,
                targets: &targets,
                diagnostics,
            };
            pass.visit(&value, &mut String::new());
        }
        if links.iter().any(|link| link["status"] == "unresolved") {
            broken.insert(source);
        }
        file["links"] = json!(links);
        if changed {
            let tree = crate::api::Tree::from_owned(document, None).map_err(|e| e.to_string())?;
            let written = host
                .write(&tree, &crate::api::WriteOptions::default())
                .map_err(|e| e.to_string())?;
            fs::write(path, written).map_err(|e| e.to_string())?;
        }
    }
    Ok(broken)
}

fn collect_html_ids(
    files: &[Value],
    trees: &HashMap<String, crate::api::Tree>,
) -> Result<(LinkIds, LinkAliases), String> {
    let mut ids = HashMap::new();
    let mut aliases = HashMap::new();
    // A fragment may name an id that raw HTML defines.
    let options = crate::api::RenderOptions {
        raw_html: true,
        ..Default::default()
    };
    for file in files {
        let output = file["output"].as_str().ok_or("invalid output name")?;
        let tree = trees.get(output).ok_or("missing imported tree")?;
        let html = crate::api::render_tree(tree, &options).map_err(|e| e.to_string())?;
        let file_ids = crate::api::rendered_ids(&html);
        ids.insert(output.to_owned(), file_ids);
        aliases.insert(output.to_owned(), crate::api::heading_aliases(tree));
    }
    Ok((ids, aliases))
}

/// The local links of one imported tree, checked and, where the check allows, rewritten in place.
struct LinkPass<'a> {
    source: &'a str,
    targets: &'a Targets,
    links: Vec<Value>,
    changed: bool,
    /// Whether a reported destination got the case of its heading id.
    recased: bool,
}

impl LinkPass<'_> {
    fn visit(&mut self, node: &mut Node) {
        self.check_node(node);
        node.for_each_child_mut(&mut |child| self.visit(child));
        let slots = match node {
            Node::BlockExtension(extension) => extension.slots.as_mut(),
            Node::InlineExtension(extension) => extension.slots.as_mut(),
            _ => None,
        };
        for slot in slots.into_iter().flat_map(ExtensionSlots::iter_mut) {
            for child in &mut slot.nodes {
                self.visit(child);
            }
        }
    }

    /// A reference use writes its definition's destination, so only the definition reports it.
    fn check_node(&mut self, node: &mut Node) {
        match node {
            Node::RawInline(raw) if raw.format == *"html" => self.raw_html(&raw.value),
            Node::RawBlock(raw) if raw.format == *"html" => self.raw_html(&raw.value),
            Node::LinkReferenceDefinition(definition) => {
                self.destination(&mut definition.href, true);
            }
            Node::Link(link) if link.target_kind.unwrap_or_default() == LinkTargetKind::Url => {
                if let Some(href) = &mut link.href {
                    self.destination(href, link.key.is_none());
                }
            }
            Node::Image(image) if image.target_kind.unwrap_or_default() == ImageTargetKind::Url => {
                if let Some(src) = &mut image.src {
                    self.destination(src, image.key.is_none());
                }
            }
            _ => {}
        }
    }

    fn destination(&mut self, destination: &mut Str, reported: bool) {
        if destination.is_empty() {
            return;
        }
        let Some((href, check, recased)) = inspect_link(destination, self.source, self.targets)
        else {
            return;
        };
        if href != **destination {
            *destination = href.into();
            self.changed = true;
        }
        if reported {
            self.links.push(check);
            self.recased |= recased.is_some();
        }
    }

    /// A URL in raw HTML is checked, never rewritten.
    fn raw_html(&mut self, html: &str) {
        for (destination, manual) in html_urls(html) {
            if manual {
                self.links.push(json!({"target":destination,"status":"unresolved","reason":"raw HTML srcset needs manual review"}));
            } else if let Some((_, mut check, _)) =
                inspect_link(&destination, self.source, self.targets)
            {
                if check["status"] == "rewritten" {
                    check = json!({"target":destination,"status":"unresolved","reason":"raw HTML link needs manual rewrite"});
                }
                self.links.push(check);
            }
        }
    }
}

/// Reports each fragment that [`LinkPass`] rewrites. It reads the encoded tree, since a typed node holds no path.
struct FragmentPass<'a> {
    source: &'a str,
    targets: &'a Targets,
    diagnostics: &'a mut Vec<Value>,
}

impl FragmentPass<'_> {
    fn visit(&mut self, value: &Value, path: &mut String) {
        match value {
            Value::Array(items) => {
                for (at, item) in items.iter().enumerate() {
                    self.step(&at.to_string(), item, path);
                }
            }
            Value::Object(node) => {
                self.report(node, path);
                for (name, child) in node {
                    if !matches!(
                        name.as_str(),
                        "pos" | "segments" | "attrs" | "data" | "metadata"
                    ) {
                        self.step(&name.replace('~', "~0").replace('/', "~1"), child, path);
                    }
                }
            }
            _ => {}
        }
    }

    fn step(&mut self, name: &str, child: &Value, path: &mut String) {
        let parent = path.len();
        path.push('/');
        path.push_str(name);
        self.visit(child, path);
        path.truncate(parent);
    }

    fn report(&mut self, node: &serde_json::Map<String, Value>, path: &str) {
        let text = |name: &str| node.get(name).and_then(Value::as_str);
        let destination = match text("type") {
            Some("link_reference_definition") => text("href"),
            Some("link") if text("key").is_none() => text("href"),
            Some("image") if text("key").is_none() => text("src"),
            _ => None,
        };
        if text("targetKind").is_none_or(|kind| kind == "url")
            && let Some((_, _, Some((from, to)))) = destination
                .filter(|destination| !destination.is_empty())
                .and_then(|destination| inspect_link(destination, self.source, self.targets))
        {
            self.diagnostics.push(json!({
                "code": "link-fragment-case-rewritten",
                "severity": "hint",
                "channel": "parse",
                "path": path,
                "message": format!("Rewrote link fragment #{from} to #{to}, the one heading id it matches without regard to case."),
            }));
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Markdown,
    Asset,
    Skipped,
}

/// The name without its `.md` or `.markdown` extension, matched ASCII
/// case-insensitively: a Unicode lowercase fold (the Kelvin sign is `k`) would
/// accept a name whose byte length no longer matches the extension.
fn markdown_stem(name: &str) -> Option<&str> {
    [".markdown", ".md"].into_iter().find_map(|extension| {
        let cut = name.len().checked_sub(extension.len())?;
        name.as_bytes()[cut..]
            .eq_ignore_ascii_case(extension.as_bytes())
            .then(|| &name[..cut])
    })
}

/// The file the walk saw, as (device, inode). A read compares it with what it
/// opened, so an entry swapped for a symlink or another file in between is
/// refused instead of followed.
type Identity = Option<(u64, u64)>;

#[cfg(unix)]
#[allow(clippy::unnecessary_wraps)]
fn identity(metadata: &fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn identity(_: &fs::Metadata) -> Identity {
    None
}

/// Open an entry for reading only if it is still the regular file the walk saw.
fn open_unchanged(path: &Path, seen: Identity, name: &str) -> Result<fs::File, String> {
    let changed = || format!("changed during migration: {name}");
    let before = fs::symlink_metadata(path).map_err(|_| changed())?;
    if !before.is_file() || identity(&before) != seen {
        return Err(changed());
    }
    let file = fs::File::open(path).map_err(|e| format!("cannot read {name}: {e}"))?;
    let opened = file
        .metadata()
        .map_err(|e| format!("cannot read {name}: {e}"))?;
    if !opened.is_file() || identity(&opened) != seen {
        return Err(changed());
    }
    Ok(file)
}

fn collect(
    root: &Path,
    dir: &Path,
    entries: &mut Vec<(PathBuf, Kind, Identity)>,
) -> Result<(), String> {
    let mut children = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .map(|entry| entry.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    children.sort_by_key(fs::DirEntry::file_name);
    for entry in children {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        let kind = metadata.file_type();
        if kind.is_dir() {
            collect(root, &path, entries)?;
        } else {
            let relative = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_path_buf();
            let name = entry.file_name();
            let classification = if !kind.is_file() {
                Kind::Skipped
            } else if markdown_stem(&name.to_string_lossy()).is_some() {
                Kind::Markdown
            } else {
                Kind::Asset
            };
            entries.push((relative, classification, identity(&metadata)));
        }
    }
    Ok(())
}

fn display(path: &Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

fn future_path(path: &Path) -> Result<PathBuf, String> {
    let mut ancestor = path.to_path_buf();
    let mut missing = Vec::new();
    loop {
        match fs::symlink_metadata(&ancestor) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(
                    ancestor
                        .file_name()
                        .ok_or("cannot resolve output path")?
                        .to_os_string(),
                );
                ancestor = ancestor
                    .parent()
                    .ok_or("cannot resolve output path")?
                    .to_path_buf();
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    let mut resolved = fs::canonicalize(ancestor).map_err(|e| e.to_string())?;
    for name in missing.iter().rev() {
        resolved.push(name);
    }
    Ok(resolved)
}

#[allow(clippy::too_many_lines)]
pub fn run(source: &str, output: &str, check_loss: bool) -> Result<u8, String> {
    let (source, output) = migration_paths(source, output)?;
    let mut entries = Vec::new();
    collect(&source, &source, &mut entries)?;
    entries.sort_by_key(|(path, _, _)| display(path).into_bytes());
    if !entries
        .iter()
        .any(|(_, kind, _)| matches!(kind, Kind::Markdown))
    {
        return Err("source contains no Markdown files".into());
    }
    let parent = output.parent().ok_or("output needs a directory name")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = parent.join(format!(
        ".{}-{}-{}",
        output.file_name().unwrap().to_string_lossy(),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    ));
    fs::create_dir(&temporary).map_err(|e| e.to_string())?;
    let result = perform_migration(&source, &output, &temporary, &entries);
    if result.is_err() {
        let _ = fs::remove_dir_all(&temporary);
    }
    let (files, assets, review, skipped) = result?;
    println!(
        "{files} file(s) converted; {assets} asset(s) copied; {review} file(s) need review; {skipped} entry(s) skipped. Report: {}",
        output.join("migration-report.json").display()
    );
    Ok(u8::from(check_loss && (review > 0 || skipped > 0)))
}

fn perform_migration(
    source: &Path,
    output: &Path,
    temporary: &Path,
    entries: &[(PathBuf, Kind, Identity)],
) -> Result<(usize, usize, usize, usize), String> {
    let mut state = MigrationFiles {
        destinations: HashSet::from(["migration-report.json".to_string()]),
        ..Default::default()
    };
    for (relative, kind, seen) in entries {
        migrate_entry(&mut state, source, temporary, relative, *kind, *seen)?;
    }
    let broken = check_links(temporary, &mut state.files, &state.assets, &state.trees)?;
    for file in &state.files {
        let source = file["source"].as_str().ok_or("invalid source name")?;
        if broken.contains(source) && !state.review.iter().any(|item| item == source) {
            state.review.push(source.to_string());
        }
    }
    state.review.sort();
    let counts = (
        state.files.len(),
        state.assets.len(),
        state.review.len(),
        state.skipped.len(),
    );
    let report = json!({"schemaVersion": 1, "sourceFormat": "gfm", "files": state.files, "assets": state.assets, "skipped": state.skipped, "review": state.review});
    fs::write(
        temporary.join("migration-report.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    // Claim the output with an exclusive mkdir: `rename` replaces an
    // empty directory on POSIX, so one created after the existence check
    // would otherwise be replaced silently.
    fs::create_dir(output)
        .map_err(|_| format!("output appeared during conversion: {}", output.display()))?;
    #[cfg(not(unix))]
    fs::remove_dir(output).map_err(|e| e.to_string())?;
    if let Err(error) = fs::rename(temporary, output) {
        let _ = fs::remove_dir(output);
        return Err(error.to_string());
    }
    Ok(counts)
}

#[derive(Default)]
struct MigrationFiles {
    files: Vec<Value>,
    trees: HashMap<String, crate::api::Tree>,
    assets: Vec<String>,
    skipped: Vec<String>,
    review: Vec<String>,
    destinations: HashSet<String>,
}

fn migrate_entry(
    state: &mut MigrationFiles,
    source: &Path,
    temporary: &Path,
    relative: &Path,
    kind: Kind,
    seen: Identity,
) -> Result<(), String> {
    let source_name = display(relative);
    if matches!(kind, Kind::Skipped) {
        state.skipped.push(source_name);
        return Ok(());
    }
    let destination = if matches!(kind, Kind::Markdown) {
        let name = relative
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Markdown filename is not UTF-8")?;
        let stem = markdown_stem(name).ok_or("invalid Markdown filename")?;
        relative.with_file_name(format!("{stem}.crv"))
    } else {
        relative.to_path_buf()
    };
    let destination_name = display(&destination);
    if !state.destinations.insert(destination_name.to_lowercase()) {
        return Err(format!(
            "two inputs map to the same output: {destination_name}"
        ));
    }
    let target = temporary.join(&destination);
    fs::create_dir_all(target.parent().ok_or("invalid output path")?).map_err(|e| e.to_string())?;
    let mut input = open_unchanged(&source.join(relative), seen, &source_name)?;
    if matches!(kind, Kind::Asset) {
        let permissions = input.metadata().map_err(|e| e.to_string())?.permissions();
        let mut copy = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut input, &mut copy)
            .map_err(|e| format!("cannot read {source_name}: {e}"))?;
        fs::set_permissions(&target, permissions).map_err(|e| e.to_string())?;
        state.assets.push(source_name);
    } else {
        migrate_markdown(state, &mut input, &target, &source_name, &destination_name)?;
    }
    Ok(())
}

fn migrate_markdown(
    state: &mut MigrationFiles,
    input: &mut fs::File,
    target: &Path,
    source_name: &str,
    destination_name: &str,
) -> Result<(), String> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(input, &mut bytes)
        .map_err(|e| format!("cannot read {source_name}: {e}"))?;
    // CARVE-P0-023: a document's ill-formed bytes are replaced, as
    // single-file migration does.
    let text = String::from_utf8_lossy(&bytes);
    let migrated = crate::api::try_migrate_markdown_for_directory(&text)
        .map_err(|e| format!("{source_name}: {e}"))?;
    fs::write(target, migrated.source).map_err(|e| e.to_string())?;
    let mut diagnostics: Vec<Value> = migrated
        .diagnostics
        .iter()
        .map(|d| serde_json::to_value(d).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    if matches!(text, std::borrow::Cow::Owned(_)) {
        diagnostics.push(json!({
            "code": "invalid-utf8-replaced",
            "severity": "warning",
            "message": "Invalid UTF-8 bytes were replaced during migration"
        }));
    }
    if diagnostics
        .iter()
        .filter(|row| row["channel"] != "import-assessment")
        .any(|row| row["severity"] == "warning" || row["severity"] == "error")
    {
        state.review.push(source_name.to_string());
    }
    state
        .trees
        .insert(destination_name.to_string(), migrated.tree);
    state.files.push(
        json!({"source": source_name, "output": destination_name, "diagnostics": diagnostics}),
    );
    Ok(())
}

fn migration_paths(source: &str, output: &str) -> Result<(PathBuf, PathBuf), String> {
    let source =
        fs::canonicalize(source).map_err(|e| format!("cannot open source directory: {e}"))?;
    if !source.is_dir() {
        return Err("source is not a directory".into());
    }
    let requested = PathBuf::from(output);
    let absolute_output = if requested.is_absolute() {
        requested
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(requested)
    };
    let output = future_path(&absolute_output)?;
    if fs::symlink_metadata(&output).is_ok() {
        return Err(format!("output already exists: {}", output.display()));
    }
    if output.starts_with(&source) {
        return Err("output must be outside the source directory".into());
    }
    Ok((source, output))
}
