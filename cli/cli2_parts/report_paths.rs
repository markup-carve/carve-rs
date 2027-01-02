/// The paths of the report flags that name a file.
fn report_paths(parsed: &Args) -> Vec<&str> {
    ["report-includes", "report-losses"]
        .into_iter()
        .filter_map(|name| str_value(parsed, name))
        .filter(|path| *path != "-")
        .collect()
}

/// C2-T-015, C2-T-053: a report never replaces an input, the product or the other report.
fn validate_report_paths(parsed: &Args) -> Result<(), String> {
    let reports = report_paths(parsed);
    for report in &reports {
        if str_value(parsed, "output").is_some_and(|out| written_to_one_file(report, out)) {
            return Err("output and report cannot share a path".into());
        }
        if parsed
            .files
            .iter()
            .any(|input| input != "-" && report_replaces(report, input))
        {
            return Err(format!("a report cannot replace an input: {report}"));
        }
    }
    if let [a, b] = reports[..]
        && written_to_one_file(a, b)
    {
        return Err("two reports cannot write the same path".into());
    }
    Ok(())
}

fn report_replaces(report: &str, path: &str) -> bool {
    absolute(report) == absolute(path) || !is_open_stream(report) && leads_to_one_file(report, path)
}

/// The resolver, which notes the first report path that leads to a file it read.
fn watch_reports(args: &Args, root: &Path, read: crate::include::Resolver) -> crate::include::Resolver {
    let reports: Vec<String> = report_paths(args).into_iter().map(str::to_string).collect();
    if reports.is_empty() {
        return read;
    }
    let root = root.to_path_buf();
    let replaced = Arc::clone(&args.replaced_include);
    Arc::new(move |request: &crate::include::Request<'_>| {
        let answer = read(request)?;
        let file = root.join(&answer.id);
        if let Some(report) = file
            .to_str()
            .and_then(|file| reports.iter().find(|report| report_replaces(report, file)))
        {
            // Only the first one is named.
            let _ = replaced.set(report.clone());
        }
        Ok(answer)
    })
}

/// C2-T-015: a report never replaces a file that an include read. The includes of the input are resolved by now, and
/// its product is not written yet.
fn refuse_replaced_include(args: &Args) -> Result<(), i32> {
    args.replaced_include.get().map_or(Ok(()), |report| {
        Err(usage(format!("a report cannot replace an included file: {report}")))
    })
}

/// Either path may be an open stream, which is compared by its absolute path only.
fn written_to_one_file(a: &str, b: &str) -> bool {
    report_replaces(a, b) && report_replaces(b, a)
}

fn is_open_stream(path: &str) -> bool {
    // Behind the descriptor of a folder, `..` leads elsewhere than the text says.
    if Path::new(path)
        .components()
        .any(|part| part == std::path::Component::ParentDir)
    {
        return false;
    }
    let path = absolute(path);
    ["/dev/stdout", "/dev/stderr"]
        .iter()
        .any(|stream| path == Path::new(stream))
        // Only a number names a stream; a path below the descriptor of a folder names a file.
        || ["/dev/fd", "/proc/self/fd"].iter().any(|dir| {
            path.strip_prefix(dir)
                .ok()
                .and_then(Path::to_str)
                .is_some_and(|fd| !fd.is_empty() && fd.bytes().all(|byte| byte.is_ascii_digit()))
        })
}
