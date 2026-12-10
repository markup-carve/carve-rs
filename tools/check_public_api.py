#!/usr/bin/env python3
"""Keep the outside-crate API open to additive public types."""
from pathlib import Path
import re
import sys

# These types are complete by definition or already hide their representation.
COMPLETE = {
    'src/api/merge.rs:MergeResult': 'fixed merged or conflicted contract',
    'src/api/source_patch.rs:SourceEdit': 'fixed version 2 wire edit, constructed by callers',
    'src/api/source_patch.rs:SourcePatch': 'fixed version 2 wire patch, constructed by callers',
    'src/api/import/options.rs:Abbreviations': 'fixed tri-state: format default, on, off',
    'src/api/tree.rs:Tree': 'private representation',
    'src/api/source_layout.rs:SourceLayout': 'private validated record',
    'src/api/patch.rs:JsonPatch': 'private operation list',
    'src/api/migrate/envelope.rs:TreeEnvelope': 'private representation',
    'src/api/mod.rs:Carve': 'private host state',
    'src/api/extension/render_context.rs:RenderContext': 'private host and depth state',
    'src/api/incremental.rs:ParserSnapshot': 'private session state',
    'src/api/extensions/mod.rs:SemanticKeys': 'private key table representation',
    'src/api/extensions/citations.rs:CslItem': 'private CSL-JSON value',
    'src/api/extensions/code_group.rs:Highlighter': 'one callback wrapper',
    'src/api/extensions/fenced.rs:DiagramBuilder': 'one callback wrapper',
    'src/api/extensions/math.rs:MathBuilder': 'one callback wrapper',
    'src/api/extensions/wikilinks.rs:UrlGenerator': 'one callback wrapper',
    'src/options.rs:CodeBlockRenderer': 'one callback wrapper',
    'src/options.rs:SocialResolver': 'one callback wrapper',
    'src/ast.rs:Children': 'private inline child storage',
    'src/ast.rs:ChildrenIntoIter': 'private iterator state',
    'src/ast/owned/fields.rs:NestedNodes': 'one child-list wrapper',
    'src/reader.rs:ReadTree': 'private validated-tree state',
    'src/owned_str.rs:Str': 'private shared-string representation',
}
FILES = [*Path('src/api').rglob('*.rs'), *Path('src/export').rglob('*.rs'),
         Path('src/options.rs'), Path('src/lint.rs'), Path('src/ast.rs'),
         Path('src/ast/owned/fields.rs'),
         Path('src/diagnostic.rs'), Path('src/reader.rs'), Path('src/owned_str.rs'),
         Path('src/lib.rs'),
         *Path('src/include').rglob('*.rs')]


def open_declarations(path):
    lines = path.read_text().splitlines()
    for number, line in enumerate(lines):
        match = re.match(r'^\s*pub (?:struct|enum) (\w+)\b', line)
        if not match:
            continue
        attrs = []
        previous = number - 1
        while previous >= 0 and lines[previous].lstrip().startswith(('#[', '///')):
            attrs.append(lines[previous])
            previous -= 1
        yield number + 1, match.group(1), any('non_exhaustive' in a for a in attrs)


def main():
    seen = set()
    errors = []
    for path in FILES:
        for number, name, marked in open_declarations(path):
            key = f'{path}:{name}'
            seen.add(key)
            if not marked and key not in COMPLETE:
                errors.append(f'{path}:{number}: {name} needs #[non_exhaustive] or a documented complete-type exception')
    for key in COMPLETE.keys() - seen:
        errors.append(f'stale complete-type exception: {key}')
    generator = Path('build/ast_fields.rs').read_text() + Path('build/ast_generated.rs').read_text()
    for emitted in ('#[non_exhaustive]\\npub enum {name}',
                    '#[non_exhaustive]\\npub struct {ty}',
                    '#[non_exhaustive]\\npub enum {node}'):
        if emitted not in generator:
            errors.append(f'generated AST loses extensibility: {emitted}')
    print('\n'.join(errors) if errors else f'public API: {len(seen)} declarations checked')
    return bool(errors)


if __name__ == '__main__':
    sys.exit(main())
