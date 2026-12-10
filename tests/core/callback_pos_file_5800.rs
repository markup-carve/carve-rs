use carve::api::{
    self, Carve, Channel, CodeBlockRenderer, Element, Error, Extension, ExtensionDeclaration,
    Options, Output, RenderContext, Renderer,
};
use carve::include::{Cause, Includes, Request};
use std::sync::{Arc, Mutex};

const POS: &str = r#""pos":{"startLine":1,"endLine":1,"startColumn":1,"endColumn":3,"startOffset":0,"endOffset":2,"file":"a.crv"}"#;

struct FileOf(Arc<Mutex<Vec<Option<String>>>>);

impl Renderer for FileOf {
    fn render(&self, node: &api::ast::Node, _: &RenderContext<'_>) -> Result<Output, Error> {
        let file = node
            .pos()
            .and_then(|pos| pos.file.as_deref())
            .map(str::to_string);
        self.0.lock().unwrap().push(file);
        Ok(Element::new("hr").into())
    }
}

#[test]
fn a_host_renderer_reads_the_file_of_its_node() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.file", "1"))
            .with_renderer(Channel::Interactive, FileOf(Arc::clone(&seen))),
    )
    .unwrap();
    let json = format!(
        r#"{{"type":"document","astVersion":"3.0","extensions":[{{"name":"ex.file","version":"1","required":false,"slots":[]}}],"children":[{{"type":"block_extension","name":"ex.file","version":"1",{POS},"children":[],"fallback":[]}}]}}"#
    );
    let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap();
    host.render_tree(&tree, &Options::default()).unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![Some("a.crv".to_string())]);
}

fn recording(seen: &Arc<Mutex<Vec<Option<String>>>>) -> Options {
    let log = Arc::clone(seen);
    let mut opts = Options::default();
    opts.code_block_renderer = Some(CodeBlockRenderer::new(move |request| {
        let file = request
            .node
            .pos
            .as_ref()
            .and_then(|pos| pos.file.as_deref());
        log.lock().unwrap().push(file.map(str::to_string));
        None
    }));
    opts
}

#[test]
fn a_code_block_callback_reads_the_file_of_a_supplied_block() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let json = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"code_block","value":"x\n",{POS}}}]}}"#
    );
    let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap();
    api::render_tree(&tree, &recording(&seen)).unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![Some("a.crv".to_string())]);
}

#[test]
fn a_code_block_callback_reads_the_included_file() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut opts = recording(&seen);
    opts.includes = Some(Includes::new(Arc::new(
        |request: &Request<'_>| match request.path {
            "part.crv" => Ok((b"```\nx\n```\n".to_vec(), "part.crv".to_string())),
            _ => Err(Cause::NotFound),
        },
    )));
    api::render("```\ny\n```\n\n{{ part.crv }}\n", &opts).unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        vec![None, Some("part.crv".to_string())]
    );
}
