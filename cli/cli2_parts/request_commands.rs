/// The arguments of `region` and `call`, whose flags have no row in `data/cli.json`.
#[derive(Default)]
struct PlainArgs<'a> {
    help: bool,
    version: bool,
    switches: Vec<&'a str>,
    operands: Vec<&'a str>,
}

impl<'a> PlainArgs<'a> {
    /// Reads the arguments by the flag rules of C2-T-008; `switches` are the further switches of `command`.
    fn read(command: &str, arguments: &'a [String], switches: &[&str]) -> Result<Self, String> {
        let mut read = Self::default();
        let mut rest = arguments.iter().map(String::as_str);
        while let Some(argument) = rest.next() {
            match argument {
                "--" => read.operands.extend(rest.by_ref()),
                "--help" | "-h" => read.help = true,
                "--version" | "-V" => read.version = true,
                switch if switches.contains(&switch) => read.switches.push(switch),
                flag if flag.starts_with('-') && flag != "-" => {
                    return Err(format!("unknown flag {flag} for {command}"));
                }
                operand => read.operands.push(operand),
            }
        }
        Ok(read)
    }
}

pub fn call_command(arguments: &[String]) -> i32 {
    let args = match PlainArgs::read("call", arguments, &[]) {
        Ok(args) => args,
        Err(error) => return usage(error),
    };
    if args.version {
        return print_version();
    }
    if args.help {
        println!("Usage: carve call\nRead one JSON API request from standard input.");
        return 0;
    }
    let mut request = String::new();
    if std::io::stdin().read_to_string(&mut request).is_err() {
        return 2;
    }
    let response = api::json::call(&request);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(response.as_bytes());
    let _ = stdout.write_all(b"\n");
    api::json::status(&response)
}

pub fn region_command(arguments: &[String]) -> i32 {
    let args = match PlainArgs::read("region", arguments, &["--code"]) {
        Ok(args) => args,
        Err(error) => return usage(error),
    };
    if args.version {
        return print_version();
    }
    if args.help {
        println!(
            "Usage: carve region [--code] NAME [file]\nPrint the region's 1-based inclusive content lines as JSON."
        );
        return 0;
    }
    let (name, file) = match args.operands[..] {
        [name] => (name, "-"),
        [name, file] => (name, file),
        _ => return usage("region expects NAME [file]"),
    };
    let bytes = match read(file) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let source = String::from_utf8_lossy(&bytes);
    let mut options = crate::include::RegionOptions::default();
    options.code = args.switches.contains(&"--code");
    match crate::include::include_region(&source, name, &options) {
        Ok(region) => output(&format!("{}\n", json!({"start":region.start,"end":region.end})))
            .map_or_else(|code| code, |()| 0),
        Err(reason) => fail("include-unresolved", format!("{file}: region {name} {reason}")),
    }
}
