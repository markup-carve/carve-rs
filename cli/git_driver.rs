//! Git passes opaque positional arguments, including paths that look like flags.
use crate::api::{self, MergeConflictReason, MergeResult, PatchOperation, Tree};
use crate::ast::owned::{Children, Node, SlotMut, Text};
use std::fs;
use std::io::Write;
use std::path::Path;

type Result<T> = std::result::Result<T, DriverError>;

enum DriverError {
    Read(std::path::PathBuf, std::io::Error),
    Io(std::io::Error),
    Tree(Box<api::Error>),
    Json(serde_json::Error),
    Invalid(&'static str),
}

impl std::fmt::Display for DriverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(path, err) => write!(f, "{}: {err}", path.display()),
            Self::Io(err) => err.fmt(f),
            Self::Tree(err) => err.fmt(f),
            Self::Json(err) => err.fmt(f),
            Self::Invalid(message) => f.write_str(message),
        }
    }
}
impl From<std::io::Error> for DriverError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}
impl From<api::Error> for DriverError {
    fn from(err: api::Error) -> Self {
        Self::Tree(Box::new(err))
    }
}
impl From<serde_json::Error> for DriverError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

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
        [cmd, name] if cmd == "diff" => {
            println!("Unmerged path {}", quoted(name));
            return 0;
        }
        [cmd, name, old, _, _, new, _, _] if cmd == "diff" => diff(name, old, new, None),
        [cmd, name, old, _, _, new, _, _, to, _] if cmd == "diff" => diff(name, old, new, Some(to)),
        [cmd, files @ ..] if cmd == "merge" => merge_request(files),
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
        return Err(DriverError::Invalid("missing document"));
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
        read(Path::new(path))?
    };
    document(&parse(&source)?)
}

fn diff(path: &str, old: &str, new: &str, rename: Option<&str>) -> Result<i32> {
    let mut name = quoted(path);
    let mut stdout = std::io::stdout().lock();
    if let Some(new_name) = rename {
        name.push_str(" -> ");
        name.push_str(&quoted(new_name));
    }
    let patch = api::diff_tree(&side(old)?, &side(new)?)?;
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
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = path.with_file_name(format!(".carve-{}-{nonce}", std::process::id()));
    let mut file = options.open(&temp)?;
    let result = (move || -> std::io::Result<()> {
        file.write_all(source.as_bytes())?;
        file.set_permissions(permissions)?;
        file.sync_all()?;
        drop(file);
        Ok(())
    })()
    .and_then(|()| fs::rename(&temp, path));
    if let Err(error) = result {
        let _ = fs::remove_file(temp);
        return Err(error.into());
    }
    Ok(())
}

fn block(mut source: String) -> String {
    if !source.is_empty() && !source.ends_with('\n') {
        source.push('\n');
    }
    source
}

fn merge_request(files: &[String]) -> Result<i32> {
    let (markers, paths) = match files {
        [flag, rest @ ..] if flag == "--markers" => (true, rest),
        _ => (false, files),
    };
    match paths {
        [base, ours, theirs] => merge(base, Path::new(ours), theirs, ours, markers),
        [base, ours, theirs, name] => merge(base, Path::new(ours), theirs, name, markers),
        _ => {
            eprintln!("{USAGE}");
            Ok(2)
        }
    }
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|error| DriverError::Read(path.to_owned(), error))
}

fn merge(base: &str, ours: &Path, theirs: &str, name: &str, markers: bool) -> Result<i32> {
    let base = read(Path::new(base))?;
    let current = read(ours)?;
    let other = read(Path::new(theirs))?;
    let (our_tree, result) = merge_sources(&base, &current, &other)?;
    match result {
        MergeResult::Conflicted(conflicts) => {
            let name = quoted(name);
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
    let our_tree = document(&b)?;
    let mut result = api::git_merge(&document(&a)?, &our_tree, &document(&c)?)?;
    // A folded paragraph may hide the anchors of independent line edits.
    if result
        .conflicts()
        .iter()
        .any(|e| e.reason == MergeConflictReason::BothChanged)
    {
        result = api::git_merge(&a, &b, &c)?;
    }
    Ok((our_tree, result))
}

fn write_merged(ours: &Path, our_tree: &Tree, tree: &Tree) -> Result<()> {
    let expected = api::encode_tree(&document(tree)?);
    if api::encode_tree(our_tree) != expected {
        let source = api::Carve::default().write(tree, &api::WriteOptions::default())?;
        if api::encode_tree(&document(&parse(&source)?)?) != expected {
            return Err(DriverError::Invalid(
                "merged source changed meaning on readback",
            ));
        }
        replace(ours, &source)?;
    }
    Ok(())
}
