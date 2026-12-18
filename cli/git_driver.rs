//! Git passes opaque positional arguments, including paths that look like flags.
use crate::api::{self, MergeConflictReason, MergeResult, PatchOperation, Tree};
use crate::ast::owned::{Children, Node, SlotMut, Text};
use std::fs;
use std::io::Write;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "Usage: carve git diff PATH OLD_FILE OLD_HEX OLD_MODE NEW_FILE NEW_HEX NEW_MODE
       carve git merge [--markers] BASE OURS THEIRS [PATH]";

pub(super) fn run(args: &[String]) -> i32 {
    let result = match args {
        [flag] if matches!(flag.as_str(), "-h" | "--help") => {
            println!("{USAGE}");
            return 0;
        }
        [flag] if matches!(flag.as_str(), "-V" | "--version") => {
            println!("carve-rs {}", api::VERSION);
            return 0;
        }
        [cmd, files @ ..] if cmd == "diff" && matches!(files.len(), 1 | 7 | 9) => diff(files),
        [cmd, files @ ..] if cmd == "merge" => {
            let markers = files.first().is_some_and(|s| s == "--markers");
            let files = &files[usize::from(markers)..];
            if !matches!(files.len(), 3 | 4) {
                eprintln!("{USAGE}");
                return 2;
            }
            merge(files, markers)
        }
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    result.unwrap_or_else(|error| {
        eprintln!("carve git: {}", quoted(&error.to_string()));
        2
    })
}

fn printable(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out
}

fn quoted(text: &str) -> String {
    printable(&serde_json::to_string(text).unwrap_or_default())
}

fn change(op: &PatchOperation) -> Result<String> {
    use PatchOperation::{Add, Copy, Move, Remove, Replace, Test};
    let (name, path, detail) = match op {
        Add { path, value } => ("add", path, serde_json::to_string(value)?),
        Replace { path, value } => ("replace", path, serde_json::to_string(value)?),
        Test { path, value } => ("test", path, serde_json::to_string(value)?),
        Remove { path } => ("remove", path, String::new()),
        Move { path, from } => ("move", path, format!("from {}", quoted(from))),
        Copy { path, from } => ("copy", path, format!("from {}", quoted(from))),
    };
    let mut line = format!("{name} {}", quoted(path));
    if !detail.is_empty() {
        line.push(' ');
        let units: Vec<_> = printable(&detail).encode_utf16().take(161).collect();
        if units.len() > 160 {
            line.push_str(&String::from_utf16_lossy(&units[..159]));
            line.push('…');
        } else {
            line.push_str(&String::from_utf16_lossy(&units));
        }
    }
    Ok(line)
}

fn parse(source: &str) -> Result<Tree> {
    Ok(api::parse(source, &api::ParseOptions::default())?)
}

fn document(tree: &Tree) -> Result<Tree> {
    let mut root = Node::Document(Box::new(api::git_document(tree)?.into_document()));
    fold(&mut root);
    let Node::Document(doc) = root else {
        return Err("missing document".into());
    };
    Ok(Tree::from_owned(*doc, None)?)
}

fn fold(node: &mut Node) {
    node.for_each_slot_mut(&mut |slot| match slot {
        SlotMut::List(list) => {
            for child in list.iter_mut() {
                fold(child);
            }
            fold_list(list);
        }
        SlotMut::One(child) => fold(child),
        SlotMut::Metadata(_) | SlotMut::Locator(_) | SlotMut::Json(..) => {}
    });
}

fn plain(text: &Text) -> bool {
    text.attrs.is_none()
        && text.data.is_none()
        && text.dir.is_none()
        && text.id.is_none()
        && text.lang.is_none()
        && text.metadata.is_none()
}

// Only soft breaks surrounded by plain text are prose wrapping. In particular,
// keep structural breaks beside comments, images and inline markup.
fn fold_list(list: &mut Children) {
    if list.len() < 2 {
        return;
    }
    let mut items = std::mem::take(list).into_iter().peekable();
    while let Some(node) = items.next() {
        let Node::Text(mut text) = node else {
            list.push(node);
            continue;
        };
        let mut joined = String::new();
        let mut trailing = None;
        while plain(&text) {
            if matches!(items.peek(), Some(Node::SoftBreak(_))) {
                trailing = items.next();
            }
            let Some(Node::Text(next)) = items.peek() else {
                break;
            };
            if !plain(next) {
                break;
            }
            if trailing.take().is_some() {
                joined.push(' ');
            }
            joined.push_str(&next.value);
            items.next();
        }
        if !joined.is_empty() {
            text.value = format!("{}{joined}", text.value).into();
        }
        list.push(Node::Text(text));
        if let Some(node) = trailing {
            list.push(node);
        }
    }
}

fn side(path: &str) -> Result<Tree> {
    let source = if path == "/dev/null" {
        String::new()
    } else {
        fs::read_to_string(path)?
    };
    document(&parse(&source)?)
}

fn diff(files: &[String]) -> Result<i32> {
    let mut name = quoted(&files[0]);
    let mut stdout = std::io::stdout().lock();
    if files.len() == 1 {
        writeln!(stdout, "Unmerged path {name}")?;
        return Ok(0);
    }
    if let Some(new) = files.get(7) {
        name.push_str(" -> ");
        name.push_str(&quoted(new));
    }
    let patch = api::diff_tree(&side(&files[1])?, &side(&files[4])?)?;
    if !patch.operations().is_empty() {
        writeln!(stdout, "diff --carve {name}")?;
        for op in patch.operations() {
            writeln!(stdout, "{}", change(op)?)?;
        }
    }
    Ok(0)
}

fn replace(path: &Path, source: &str) -> Result<()> {
    let permissions = fs::metadata(path)?.permissions();
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let temp = path.with_file_name(format!(".carve-{}-{nonce}", std::process::id()));
    let mut file = options.open(&temp)?;
    file.write_all(source.as_bytes())?;
    file.set_permissions(permissions)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)?;
    Ok(())
}

fn block(mut source: String) -> String {
    if !source.is_empty() && !source.ends_with('\n') {
        source.push('\n');
    }
    source
}

fn merge(files: &[String], markers: bool) -> Result<i32> {
    let ours = Path::new(&files[1]);
    let base = fs::read_to_string(&files[0])?;
    let current = fs::read_to_string(ours)?;
    let other = fs::read_to_string(&files[2])?;
    let (our_tree, result) = merge_sources(&base, &current, &other)?;
    match result {
        MergeResult::Conflicted(conflicts) => {
            let name = quoted(files.get(3).unwrap_or(&files[1]));
            for conflict in conflicts {
                let reason = serde_json::to_string(&conflict.reason)?;
                eprintln!(
                    "{name}: {} at {}",
                    reason.trim_matches('"'),
                    quoted(&conflict.path)
                );
            }
            if markers {
                replace(
                    ours,
                    &format!(
                        "<<<<<<< ours\n{}=======\n{}>>>>>>> theirs\n",
                        block(current),
                        block(other)
                    ),
                )?;
            }
            Ok(1)
        }
        MergeResult::Merged(tree) => {
            write_merged(ours, &our_tree, &tree)?;
            Ok(0)
        }
    }
}

fn merge_sources(base: &str, current: &str, other: &str) -> Result<(Tree, MergeResult)> {
    let (a, b, c) = (parse(base)?, parse(current)?, parse(other)?);
    let read = api::TreeReadOptions::default();
    let our_tree = document(&b)?;
    let mut result = api::merge_tree(&document(&a)?, &our_tree, &document(&c)?, &read)?;
    // A folded paragraph may hide the anchors of independent line edits.
    if result
        .conflicts()
        .iter()
        .any(|e| e.reason == MergeConflictReason::BothChanged)
    {
        result = api::merge_tree(&a, &b, &c, &read)?;
    }
    Ok((our_tree, result))
}

fn write_merged(ours: &Path, our_tree: &Tree, tree: &Tree) -> Result<()> {
    let expected = api::encode_tree(&document(tree)?);
    if api::encode_tree(our_tree) != expected {
        let source = api::Carve::default().write(tree, &api::WriteOptions::default())?;
        if api::encode_tree(&document(&parse(&source)?)?) != expected {
            return Err("merged source changed meaning on readback".into());
        }
        replace(ours, &source)?;
    }
    Ok(())
}
