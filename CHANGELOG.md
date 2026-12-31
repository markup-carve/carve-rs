# Changelog

All notable changes to carve-rs are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Entries for 0.1.5 and earlier are archived in
[CHANGELOG-0.1.md](https://github.com/markup-carve/carve-rs/blob/main/CHANGELOG-0.1.md),
which the published crate does not carry.

## [Unreleased]

## [0.2.5] - 2026-12-31

carve-rs 0.2.5 fixes a line of attribute text that 0.2.4 could add above a table.

### Fixes

- HTML import and `write` no longer put a line such as `\{widths=,30}` as text above a table when a column without a width or alignment stands before one that has it. The list of widths or alignments is left out, the other lists of the table stay, and the report names the table's `columns` once. This was a regression in 0.2.4 (#6494, markup-carve/carve-js#7077).

## [0.2.4] - 2026-12-31

carve-rs 0.2.4 keeps more of your document when formatting, importing and exporting, caps includes at 1,000 per document and can draw charts from tables.

### Breaking

- One expansion reads at most 1,000 includes, refused ones counted too. Past the cap an include stays unexpanded and `include-budget` reports it. The `count` limit of `Includes` lowers the cap and cannot raise it, so split a document that needs more (#6330, markup-carve/carve#8821).
- The lint `rules` option accepts lint codes only. A parse, render-loss or obsolete id is an option error worded as in carve-js and carve-php. Remove such ids from your configuration; the report counts suppressed findings (#6069).
- The JSON calls `write` and `writeWithDiagnostics` check options against the write target. An option the target does not read, such as `alignTables` for HTML, is refused with the reason `unread-option`, and one it does read, such as `softBreak` for HTML, is accepted. Remove the option the error names (#6091).

### Fixes

- A straight quote behind a colon or an equals sign closes when a space, the end of the text or closing punctuation follows, so `"Note:"` no longer ends in an opening quote. Re-check pinned HTML with such quotes (#6271, markup-carve/carve#8734).
- An image keeps percent signs in its alt text, also over several lines, behind an unclosed note and in a long paragraph. Images and notes read the same behind any number of unclosed openers (#6174, #6178, #6182, #6186, #6202, #6213, #6231, #6245, #6253, #6264, #6274, #6296).
- A `+` region keeps the attached code, lazy lines, comments and quote captions of its target and ends where the target ends. A standalone `+` ends a code fence or comment block that opens left of the item's content column (#6142, #6147, #6149, #6163, #6167, #6201).
- A task box below a marker-line `+`, a carriage return in a snippet line and an attribute block without content read as the specification says (#6127, #6156, #6195).
- Deeply nested snippet copies render in full. A refused snippet in an include caption produces one diagnostic at the original caption. A snippet copy keeps its content, attributes and languages and resolves its references in the file of its definition (#6065, #6066, #6195, #6206, #6219, #6261, #6301).
- Included footnotes read the notes of their own file and keep one backlink. Render losses of included content are reported at their place in the included file, and repeated definitions of an included file are reported (#6329, #6348).
- The WASM command no longer runs out of stack on long chains of deeply nested included files. It parses, checks and formats chains of up to 17 files in full; HTML still ends at 801 nested blocks, as in native builds (#6412, #6460).
- An extension written as its fallback keeps its attributes, language and direction on a wrapping `<div>` or `<span>`, and an extension copied by a glossary, an index or a table of contents keeps its own (#6120, #6138, #6219, #6221, #6228, #6234, #6272, #6324).
- The panel of a tab carries the authored id, classes and other attributes of its tab, so a link to the tab has a target (#6387, markup-carve/carve#8880).
- A reference's language wins over the language of its link definition, and a cross-reference to a duplicate id takes the first node in document order (#6145, #6252, #6275).
- List tables keep their caption where a profile refuses the extension, and resolve their references in every export. A refused link under the comment profile keeps its notes (#6359, #6371, #6377).
- A claimer can return the node it claimed as a child without overflowing the stack, and a host can register a renderer for a member that an enabled extension brings (#6310, #6370).
- The index links a term of a snippet definition where the snippet is used, finds footnotes and headings in the right file, and counts everything it writes against its size budget (#6242, #6252, #6266, #6276, #6286, #6295, #6325).
- Render losses name the path and the source range of the node they are about, and the attributes of a claimed container are reported once (#6242, #6316, #6343).
- The error for an extension node without a required slot names that node, and the rules of an extension apply only where it is registered (#6247, #6272).
- The JSON calls `write` and `writeWithDiagnostics` read the `layout` of the request. They used to ignore it, so `1. a` was written as `. a` (#6399).
- Tree JSON is checked for its nesting depth before it is read, so a deep tree no longer ends the WASM builds. Native builds keep 32,768 levels, the WASI build takes 1,350 and the browser build 1,000. The command line reads the JSON of a deep tree in `ast`, `flatten` and `merge --json` (#6395, #6414).
- The writer uses the same rules as the parser for delimiters, brackets, punctuation and line starts, and adds a backslash only where the text needs one. It preserves trailing backslashes in nested text, resolves links against the whole document and keeps adjacent markup separate. Re-check pinned `carve fmt` output (#6059, #6061, #6062, #6063, #6064, #6067, #6128, #6145, #6147, #6155, #6159, #6164).
- Literal text that five default lint rules report keeps exactly one escape when written back. A bare highlight pair after a comparison sign gets its escape (#6072, #6123).
- Notes, carets, arrows and brackets in front of a link keep the escapes they need and read back unchanged (#6166, #6175, #6181, #6193, #6204, #6226, #6238, #6251, #6262, #6269, #6278, #6281).
- The writer adds no backslash to a `*` or `/` that stands directly behind a mention, a tag or an abbreviation, where it cannot open: `@u*b* \*d*` stays as written (#6464).
- An image in an inline footnote keeps the brackets of its alt text bare where the note reads them back, as in `^[![[^[b] c] d](u)]`, matching the other engines (#6465, markup-carve/carve#8980).
- The writer escapes every bracket of a text `^[![^[]` before a link whose text is a caret, as carve-js and carve-php do. It used to escape only one closing bracket (#6466, markup-carve/carve#8979).
- The writer joins the attribute blocks of a link or span whose text is a caret behind a text `^[`, also where an open bracket stands before it, and reports no false loss there (#6456).
- Where no other spelling reads back, the writer escapes the punctuation of the affected text in one step instead of dropping a node (#6290).
- A line comment stays on its own line and is left out and reported in a line block. Formatting no longer moves the lines of a braced comment (#6222, #6302, #6308, #6397).
- A line break in a pipe table cell is written as a continuation row, and HTML import keeps a `<br>` in such a cell as a hard break. A row whose breaks would add more than 10,000 empty cells gets spaces, with a report (#6282, #6311, #6317, #6349, markup-carve/carve#8738).
- The writer puts an empty comment into an empty list item, description or term, so the list around it reads back. Blank blocks and line breaks in front of the content no longer end the list (#6153, #6250, #6287, #6327, #6341, #6346, #6438, #6440).
- A blank line in a code span is written as spaces, with a report, instead of breaking the span. A table cell that holds only soft breaks is written as an empty cell (#6335, #6402).
- An inline extension is written in its source form only where that form reads back in its place, and as its fallback otherwise. A field without a spelling no longer costs the whole extension (#6165, #6170, #6185, #6224, #6257, #6362).
- A supplied `colspan` without span marks is written as at most 1,000 columns, with a report. Rendering and ProseMirror conversion no longer take time or memory by the count (#6432, #6434, #6436, markup-carve/carve#8946).
- The writer reports each lost node, field, line break and text once, at its own place in the tree. Losses beside another loss, behind a line comment, in nested small caps, in line blocks and in the document's own fields used to go unreported (#6073, #6091, #6165, #6220, #6241, #6270, #6288, #6294, #6297, #6314, #6361, #6368, #6372, #6400, #6425, #6462).
- It also reports a lost mention or tag when an equal one in a copied citation or in a text stands elsewhere in the source, a text that reads back as an arrow, and the losses in a caption below a section (#6443, #6447, #6454, #6475, #6476).
- Table losses are reported at the cell, comment, group or span that is lost, not at the whole table, also where a code span joins two cells. A cell that reads back is not reported (#6277, #6378, #6401, #6417, #6427, #6429, #6430, #6433, #6442, #6448, #6455).
- Text beside a lost node keeps its escapes and no longer reads back as a link, a raw node, a comment, an arrow or an attribute (#6304, #6312, #6318, #6332, #6355, #6364, #6369, #6374, #6380, #6381, #6385, #6390, #6404, #6416, #6428, #6441, #6445).
- Content written without its `section`, or as the `fallback` of an extension, gets the same escapes as content elsewhere. Text such as `"q"` below a section used to read back as curly quotes without a report (#6451, #6458).
- Links and images stay in place beside another loss, in front of a line comment and behind a copied citation, or have a report (#6398, #6437, #6444).
- An item that holds only a carriage return no longer adds a needless escape to the items behind it, and only the carriage return is reported as lost (#6469, markup-carve/carve#8978).
- `comment-in-reference-label` follows the parser: it reads code spans, notes, images and wrapped lines before it reports a comment. `formatWithDiagnostics` lists parse findings in source order (#6120, #6137, #6159, #6169, #6174, #6178, #6180, #6217).
- Lint `deprecated-separator-row` no longer reports a row below a head, a row with a colon between hyphens or a no-break space, or a row below a first row of hyphens that has a row attribute. It now sees past a row attribute, a comment line and an empty continuation row above it. `comment-splits-table-row` reports a comment inside a table row that starts on the line of a list marker, a description marker or a footnote label (#6471, markup-carve/carve#8881).
- Fence repairs preserve stacked attributes. A lone dot stays inside its list item, and metadata-like text inside a fence stays literal. `carve fix` leaves out a fix that would break a reference (#6056, #6058, #6326, #6338).
- `carve fix` leaves a line alone that is code once the bullets around it are fixed. With `djot-plus-bullet` turned on, it changed a `+` line of a code block in a `+` list item into `-`. It rewrites every `+` bullet of a list with uneven markers (#6461, #6477, markup-carve/carve#8907).
- `renderDiff` marks changed captions, attributes, emptied paragraphs, unresolved references and content outside the profile, leaves an unchanged footnote section unmarked, and renders deeply nested snippets (#6217, #6242, #6272, #6283, #6325, #6337, #6340, #6356, #6379, #6407).
- Markdown, plain-text and ANSI exports give each footnote of an expanded document its own label. Markdown export replaces a label that GFM does not read with `note_1`, `note_2` and so on (#6309, #6333, #6403, markup-carve/carve#8823, markup-carve/carve#8900).
- Markdown export writes the right anchor for repeated headings and for headings with footnotes, and no empty lines for dropped content. The exports keep unreferenced notes, link titles, empty code lines, a final backslash and long item numbers (#6313, #6315, #6319, #6324, #6415, #6420).
- An imported document's `carve.source` names the format the caller imported (`markdown`, `gfm`, `djot`, `bbcode` or `html`). Every import used to record `html` (#6054, #6055).
- HTML imports report a blank line inside inline code as a lost structure, and keep the earlier line break when code can continue in more than one place, matching the other engines. Raw HTML behind a `meta` that names an encoding is read to its end (#6068, #6373).
- Markdown, GFM and Djot import keep a code span directly before an HTML tag, references around tags, headings below task items and authored classes. They report an empty heading and a Djot `(1)` marker that is lost (#6218, #6237, #6303, #6320, #6386, #6389, #6392).
- BBCode import reads a marker behind a literal bracket, ends a code tag at its own closer, and refuses malformed bytes with an encoding error instead of replacing them (#6303, #6396).
- Folder import checks links and images in raw HTML and no longer rewrites a link to a numbered heading id (#6344, #6347).
- `--output` keeps its file when a run gives no result, and keeps an input of the same name when the run has no result for it (markup-carve/carve#8913). Includes of an entry file outside the include root resolve from its own directory (#6394, #6405, #6410).
- A report path that leads to an input, to `--output` or to the other report is refused with status 2, also through a link. Before, the report replaced that file (#6490, markup-carve/carve#9001).

### Improvements

- The optional `table_chart` extension draws a bar, line or pie chart from a pipe table and keeps the table below it as the accessible data. `enable_standard`, the JSON form and `--extensions` select it as `carve.tableChart` (#6418, #6479, markup-carve/carve#8921).
- New lint rule `markdown-table-separator-row`, on by default: it reports the separator row of a pasted Markdown table when every cell has three or more hyphens. `deprecated-separator-row` stays a migration notice for rows with a shorter cell, and the two never report the same row (#6471, markup-carve/carve#8881).
- Word and Google Docs paste reads CSS page breaks as page breaks and keeps CSS comments, snippet copies and section headings around them (#6230, #6246, #6256, #6267).
- GFM import resolves links to repeated headings by their GitHub anchor (#6331).
- HTML import names the `listTable` option where it flattens the blocks of a table cell (#6285).
- Repeated openers, nested references, claimed divs, wide tags, attribute runs, many short blocks and tables with many losses are read, written and linted in linear time. Deep HTML is refused early (#6158, #6210, #6216, #6223, #6225, #6239, #6307, #6342, #6357, #6358, #6367, #6393, #6406, #6424, #6439).
- `fmt`, parse and import skip checks that cannot change the result and use less stack and memory. Tables where both a cell and the caption need a repair still format slower than in 0.2.3 (#6363, #6409, #6413, #6419, #6453, #6459, #6468, #6473, #6279, markup-carve/carve#8781).
- The docs show how to migrate stored trees to AST 3.0 and set heading shift on `RenderOptions`, the command table includes BBCode and grouped lint output, and the reference and migration pages name the current API (#6121, #6384).
- Dependency updates include libc 0.2.192 and smallvec 1.16.7 (#6248, #6249).

## [0.2.3] - 2026-12-17

carve-rs 0.2.3 reads the editor JSON of the coming Tiptap kit and points diagnostics at the exact place in the source.

### Fixes

- `from_prosemirror` reads the text of comments, raw blocks and frontmatter from the node's `value` attribute as well, and a figure's image line as `carveMedia`. A coming version of the Tiptap kit saves them that way; without this the text was dropped and the figure refused (#6022).
- `from_prosemirror` gives writable trees for edited comments, raw blocks and frontmatter: a new comment gets a form, a comment with a second line becomes a block comment, and a missing line feed at the end is added. A figure with comment lines behind its image converts instead of failing (#6022).
- An edit in one cell of a pipe table leaves the spelling of the other rows alone in a source patch (#5988).
- The writer keeps an underline that ends in a tag or mention and literal hyphens between dashes (#6019, #6020).
- The writer no longer escapes a strong span that only looks like an abbreviation, and images in a tight list item keep their paragraph when a lone carriage return follows (#5989).
- A list item at the nesting limit is read by its marker, so a different bullet no longer counts as a sibling (#5989, #6021).
- The formatter keeps the line wraps of table cells in a footnote (#6004).
- An empty URL policy in JSON options applies the default deny list. It used to be refused as an invalid option (#6007).
- Raw values and symbols stay in the text when a render profile reduces a quote to text (#5999).
- Lint reports bidirectional controls in fenced code and an unclosed strong opener before a thematic break. Its positions are right behind a byte-order mark, a NUL and CRLF line ends (#5998, #6000, #6009, #6010, #6011).
- Parse, render and formatter diagnostics point at the exact place in the source, also for links that resolve through a definition, social links and tables in a quote (#6001, #6003, #6013, #6014, #6015, #6016, #6017, #6018). Plain parse and render calls skip that work (#6024).
- Editor saves encode whitespace in link and image addresses, retain destinations after heading or definition deletion and handle Windows line endings (#6032, #6033, #6035).
- Standalone images keep multiline alt text, even when a line resembles a table or thematic break (#6037, #6043).
- The writer preserves literal carets before hard breaks and escapes brackets that could start unintended footnotes (#6027, #6031).
- Lint flags comment-shaped emphasis only when literal stars appear at both ends of the same span (#6034, #6038).
- Attributes attached directly to a raw fence produce only one diagnostic (#6040).
- HTML import keeps code spans whose line breaks would not read back, writing them on one line instead of dropping the code (#6049).
- HTML import writes stanzas inside quotes and list items with the quote or item prefix on every line, and reports a span interrupted inside emphasis or strong at the span itself (#6050, #6051).

### Improvements

- `carve git diff` and `carve git merge` are opt-in Git drivers: diffs list tree changes and ignore rewrapped prose, and merges combine independent edits and retry a conflict on the lines it touches. Configure them as the README describes (#6045, #6046).
- Git merges conflict when one side deletes text the other side replaces, and accept a replacement that extends the other side's same change (#6047).
- HTML round trips preserve frontmatter formats, attributes and values (#6025).
- Div and code fence openers accept attributes and merge them with preceding attributes (#6041).
- Style checks are opt-in, and six lint checks now use context to reduce false positives (#6042).
- CLI rendering skips work for unused diagnostic paths (#6036).
- Dependency updates include comrak 1.4.0, memchr 2.8.4 and serde 1.0.230 (#6028, #6029, #6030).

## [0.2.2] - 2026-12-14

carve-rs 0.2.2 adds document paste adapters, import alignment options and tree editing tools while improving import, export and writer fidelity.

### Improvements

- `carve merge --keep-layout` retains the layout of ours, and tree builders from C2-T-082 are available (#5939, #5942).
- Per-rule lint trigger and near-miss pairs come from the spec; lint of spec tooling uses fewer instructions (#5940, #5954).
- HTML import can map text and vertical alignment into opt-in classes, including cell declarations written in either CSS property (#5969, #5972).
- Word and Google Docs paste adapters bring document content into Carve; inherited Google Docs styles are retained (#5970, #5973).

- `carve COMMAND --help` says what the command and each of its flags do, shows the short form next to the long one and no longer prints `switch` as a value (carve#8147, #5911).
- JSON node-kind lookup and parser diagnostics do less repeated lookup work (#5902, #5903).

### Fixes

- GFM setext assessment points to the correct source location (#5933).
- BBCode mapped losses follow the recovered tag tree; dropped fence info is reported as `import-attribute-dropped`, and HTML import keeps a definition's authored `lang` key (#5938, #5941, #5943).
- Markdown export keeps nested star delimiters at an enclosing mark's edge (#5945).
- Tree merge reports a conflict when a revision duplicates an id-less base sibling (#5946).


- The Markdown export reads back as the tree in more places: a literal `!` before a link is escaped instead of turning the pair into an image, a thematic break that starts a `-` list item is written as `***` instead of `---`, which ended the list, a backslash before punctuation in a link destination is escaped, a comment before an item's first block no longer decides the list spacing, and a tight list whose items do not start with a paragraph is written loose so its paragraphs keep `<p>` (#5952, port of carve-js#6590).
- HTML import locates foster-parented elements, keeps the range of an element whose head text pops it, and preserves CDATA text source spans (#5887, #5894, #5900).
- Extension-rendered footnote slots keep their marks, and render diffs compare the result after structural transforms (#5889, #5912).
- Djot import keeps lazy quote content after nested quoted fences (#5891, #5913).
- Capped inline note retries keep their closing spans and the final note after an image; nested same-label GFM notes keep their text (#5891, #5904, #5918, #5926).
- GFM import reports losses for escaped angle email links and links flattened inside image descriptions, preserves escaped brackets in footnote labels, and recognizes email and `www` links at their proper boundaries (#5905, #5906, #5915, #5920, #5921).
- Markdown import and writer preserve definition-first list items, unclosed definition titles, and the shared import cases (#5922).
- Standard extensions render structured output in diffs, so removed content remains HTML instead of escaped markup (#5924).
- Writer repair keeps adjacent bracket kind escapes, multiline comments, tilde line-kind openers, and braced kind openers (#5914, #5916, #5919, #5923).
- Writer bulk repairs escape closers exposed by proposed opener escapes (#5908).
- Writer opener lines stay aligned after multiline inline content (#5907).
- Djot note calls retain attributes when definitions move; GFM directive titles and escaped siblings keep their call and note order (#5862, #5934, #5961).
- Continued image captions retain escapes and hard breaks, and block fence openers on following alt lines remain text (#5951, #5962).
- Adjacent code spans and empty runs report losses at the affected node without dropping text; diagnostics for longer empty runs stay aligned (#5958, #5959, #5966, #5968).
- GFM definitions preserve following hyphen and indented code boundaries; Djot unclosed container fences keep the terminal blank (#5963, #5965).
- Recognized fence line options become attributes during fix and import, including when a fence is repaired (#5964).
- Leading empty blocks retain their source line, and writer code losses follow text and hard breaks (#5971, #5975).
- Import and render diffs preserve the tracked source and host structure, including mapped mark identity and partial edits (#5977, #5982).
- Inline parsing retains authored spans at the depth cap and settles notes next to capped images, including image rereads (#5978, #5979, #5983).
- Each GFM table note label gets its own key, so repeated labels do not reuse another note's text (#5980).

## [0.2.1] - 2026-12-12

carve-rs 0.2.1 types the public API more strictly, brings back 0.1 features and follows the 0.2.1 specification. `docs/migrating-from-0.1.md` covers each breaking change.

### Breaking

- `IncrementalParse` exposes its parsed tree as `.tree` instead of `.document`, matching the other public parse and import results (markup-carve/carve#7801, #5609).
- The diagnostic record fields `Entry::code`, `Entry::severity`, `Entry::channel`, `Assessment::fidelity` and `Assessment::confidence` are enums; read them with `.as_str()` or match the enum. JSON output is unchanged (#5472, #5476, #5481).
- The engine modules behind `carve::api` are private; import from `carve::api` and `carve::api::ast` instead of the crate root (#5505).
- Each stage takes its own options: `FormatOptions` for `format`, `WriteOptions` for supplied trees, `RenderOptions` for HTML and a per-target export options struct for each export target. A value from the wrong stage returns `Error::Option` (#5485).
- Extension renderers, code-block callbacks and the `RenderContext` helpers take typed AST nodes instead of `serde_json::Value`, and `api::render_view` returns `api::RenderView` (#5474, #5486, #5499).
- `migrate_tree` takes `MigrateOptions` and returns `MigrationResult`, and the `import_document_with*` variants fold into the per-format import options (#5480, #5492).
- A lone `+` at column 0 under a list item or quote, or `- +`, now attaches the next block; write `\+` for a literal plus. `carve lint` reports `plus-attach` and `carve fix` writes the plus-free form (#5498).
- `carve fmt` and tree writes follow the Stage B escape procedure, so escape placement changes for some inputs. Pin the exact version where CI runs `fmt --check` (#5488, #5519, #5530).
- Extension claimers receive the claimed node typed (`api::ast::Node`) with the file it came from, a typed `ClaimSource`, and `Claim::source_name` over typed nodes; they return `Claimed` instead of `serde_json::Value` (#5500).
- AST trees and envelopes use version 3.0, with host identity in each node's core `id` field; AST 2.x and retired identity declarations are refused (#5606).
- `carve import` writes the nearest source and exits 0 when source cannot spell a field or node, reporting each loss; pass `--strict-losses` to keep failing the file (markup-carve/carve#7524, #5645).

- `parse` takes `ParseOptions` and rendering takes `RenderOptions` instead of one shared `Options`; render labels are a typed `Labels` record, and the result types carry the carve-js names (`ParseResult`, `RenderResult`, `LintResult`, `MigrationResult`, `WriterResult`). `api::lint` takes a source only; lint a prepared document with `prepared.lint()` (markup-carve/carve#8042, #5830).
- Source positions are `api::ByteRange` (`start_offset`, `end_offset`), replacing `api::Range` and `api::ast::Pos`, and diagnostic codes are kebab-case (markup-carve/carve#8042, #5828).
- Include resolvers return `IncludeAnswer`, `api::region_lines` is renamed `include_region` and takes `RegionOptions`, `SourcePatchDiagnostic::code` is a `RecordCode`, and `export::EXPORT_LOSS_CODES` lists `DiagnosticCode` values (#5644, #5831).
- `TreeReadOptions::annotations` takes typed `AnnotationRanges`, and `JsonPatch` exposes typed patch operations instead of `serde_json::Value` (#5837, #5840).
- The flat `api::ImportOptions` and `export::ExportOptions` are removed. Each import format and export target has its own `#[non_exhaustive]` options struct (`HtmlImportOptions`, `MarkdownImportOptions`, `GfmImportOptions`, `DjotImportOptions`, `BbcodeImportOptions`, `MarkdownExportOptions`, `PlainTextExportOptions`, `AnsiExportOptions`) with shared settings under `common` (markup-carve/carve#8042, #5849, #5854).
- `Carve::enable_standard` and the lint extension lists take `StandardExtension` variants instead of name strings, include resolvers receive `Request::options` as typed `IncludeOptions`, `TreeChange::node_type` is `Option<NodeType>`, and `SourceLayout` and `MigrationResult` expose typed records (markup-carve/carve#8042, #5849, #5852).
- The ProseMirror bridge has one call per direction that takes the host (`to_prosemirror`, `from_prosemirror`), callbacks and results use typed editor nodes (`PmNode`) and Carve nodes, and refusals are `api::Error::ProseMirror` instead of `ProseMirrorError` with JSON values (markup-carve/carve#8042, #5651, #5821).
- `JsonPatch::from_value`, `from_json`, `TryFrom<Value>` and `Deserialize` reject a malformed operation when the patch is built; 0.2.0 left that to `apply_patch` (#5847).
- HTML import refuses an unknown `labels` key with `Error::Option`, category `usage`, instead of ignoring it (markup-carve/carve#8058, #5851).
- Removed 0.2.0 names without an alias, among them `api::validate_layout`, `api::try_render_html_streaming` and `StreamOutcome`, the `*_with` tree calls, `api::lint_with_suppressed`, `api::ImportBudget` and `api::LossOptions`, and `Error::ExportCapped`, `Error::ImportDepthLimit` and `Error::status()`. `UPGRADING.md` lists every removed name with its replacement (#5643, #5656, #5838).

- `api::Error` follows the spec error table: each variant carries that error's fields and a typed reason code (`Error::reason()`), struct variants are `#[non_exhaustive]`, `Error` no longer derives `Eq`, and `carve call` error JSON gains `reason` (#5648).
- `import_document(input, &options)` is the one import call: `Carve::import_from` and `import_from_with_heading_ids` are gone, and Markdown abbreviations take `api::Abbreviations` instead of `Option<bool>` (#5653).
- Export calls return `Exported` and `export::export_with_report` is removed; `HtmlWriter` and `CarveWriter` are `#[non_exhaustive]`, and `Carve::write_to` always goes through the registered writer (#5649).
- Layout records and tree patches are typed: `diff_tree` returns `Result<JsonPatch, Error>`, `apply_patch` takes `&JsonPatch`, `WriteOptions::layout` is a `SourceLayout`, and `write` checks the layout sidecar against its tree and refuses a malformed one with `Error::Layout` (#5650, #5656).
- Tree calls take one trailing options reference (`decode_tree`, `validate_tree`, `merge_tree`, `apply_patch`, `summarize_tree_changes`, `create_source_patch`), `migrate_tree` reads JSON text, `apply_source_patch` replaces `apply_source_patch_text`, and `lint` returns `Linted` instead of a list (#5654).
- `api::incremental` needs the `unstable-incremental` Cargo feature and is outside semver. Its node identity sidecar is removed in favor of the core `id`, its errors are `api::Error`, and `reparse` borrows the snapshot (#5652).
- `PreparedLint::parse_record()` is `diagnostics()`, `write_with_diagnostics` and `format_with_diagnostics` return `WriteResult { source, diagnostics }`, and `LintOptions::raw_html` is removed (#5664).
- Closed option sets are typed: `LintOptions::rules` takes `RuleSetting`, `LintOptions::platforms` takes `Platform`, `allow_losses` takes `DiagnosticCode` values, and `CodeBlockRenderer` takes one `CodeBlockRequest` (#5667).
- Extension renderers receive the owned public node and return structured `Output` instead of an HTML string. Raw HTML output needs `Extension::with_trusted_raw(true)`, `Extension` and `Matcher` are built through constructors, and `api::ast::arena` is no longer public (#5657, #5804).
- Standard extension factories take one `#[non_exhaustive]` options struct by value, and the highlighter, diagram, math and URL callbacks take request structs (#5669).
- Owned AST: `Pos` carries the included `file` and is `Clone` instead of `Copy`, owned nodes no longer implement serde (use `decode_tree` and `encode_tree`), extension `slots`, `source` and `payload` are typed, and the generated metadata, declaration, resource, include and citation fields are typed (#5661, #5677, #5826).
- Command line: `--version` prints `carve-rs VERSION`, `carve fix` refuses `--fix` and `--no-fix`, `--batch` is removed, and `carve region` errors use the category format. `carve::run_command_line` takes the arguments and returns an `ExitCode`, and the `profile` Cargo feature is renamed `unstable-profile` (#5655, #5665).
- Lint entries come in source position order; entries from included files are no longer appended at the end (#5682).
- `<=>` renders as literal text; 0.2.0 rendered `⇔`. Write `<==>` for `⇔` (markup-carve/carve#8096, #5876).

`UPGRADING.md` has the before and after code for the 0.2.1 changes; `docs/migrating-from-0.1.md` covers the move from 0.1.

### Fixes

- `api::json::call` and `carve call` return a usage error instead of aborting the process on a request nested past the reader bound (#5848).
- `carve fmt --output` no longer empties the source when the output path is a symlink or hard link to it (#5839).
- Lint warns when a snippet use contributes to a generated heading id; `carve fix` pins a safe id and updates its references (#5452).
- Keep the core inline span in a tabs fallback inside a claimed div (#5422).
- Writer: loss reports for empty and adjacent caption content, the cost of direct writes, and a stable `fmt` for continued table cells that end in a hard break (#5463, #5466).
- HTML rendering: heading references keep their spelling when the profile hides the target, xref titles drop a later caption number mark, supplied captions number from their heading mark, textless task checkboxes get a name, and definition-derived reference attributes survive a `roundtrip` render and import (#5451, #5477, #5482, #5484, #5534).
- Markdown export escapes every line-start pipe (#5465).
- Djot import keeps table captions across comments, drops empty inline markers around comments, keeps heading attributes when the id is empty, keeps a heading reference on an authored id that an earlier heading also generated, and keeps a note reference id written `ID=` (#5453, #5454, #5487, #5540, #5541).
- HTML import: text that a cell line break leaves inside an inline element is joined, nested anchor source ranges end at the implied close, unused heading id carriers and replaced figure attributes are reported, the shared import fixtures pass for their listed causes, and an import whose internal tree cannot decode fails instead of reporting success (#5475, #5489, #5515, #5516, #5517, #5528, #5535).
- Prose writes and HTML import of lists and tables no longer cost more instructions than 0.2.0 (#5525, #5526, #5544).
- A panic inside parse, import, snippet expansion or write no longer leaves thread-local state behind for the next call (#5508).
- The typed API and `import --allow-loss` refuse an `allowLosses` value that is no render-loss code, as the JSON boundary already did (C2-H-204, #5537).
- `carve fmt` and tree writes match the shared Stage B escapes beside a no-break space, before a cell pipe in a quoted brace value, for a caption that starts with a break, and for emphasis, strong and glued backticks in captions (CC-3119, CC-3120, CC-3122, #5098, #5370).
- A supplied table keeps an imported colspan or rowspan on a cell that no span mark joins, and later cells keep their column (markup-carve/carve#7738, #5549).
- Supplied table span marks render only when their grid owner can join the marked cells (#5553).
- Tree change summaries pair moves across parents, use the earlier path for removals, and avoid reporting both sides of a sibling swap as moved (#5559).
- Table preservation reports place head marks on the grid (#5560).
- Markdown and GFM import honor the 0.1 switches for highlight, superscript, inline footnotes, attributes, fenced divs, and abbreviations (#5586).
- Markdown and GFM import preserve reference links and their titles (#5590).
- Stage B writer escapes cover kind openers, authored-block fallback, and lazy label lines (#5591).
- GFM import preserves abbreviation expansions and heading resolution results (#5599).
- Writer loss reports cover unheld constructs in heading, term, table, caption, and line-block leaves (#5602).
- `merge_tree` reports a concurrent sequence edit when a move separates the anchors of an insertion gap (#5603).
- Upgrade lint and fix handle former semantic inline names (#5604).

- Djot import follows djot.js in more places: list ends and item columns, whitespace-only lines in containers, fence lines inside item paragraphs, code columns under list items and tasks, attributes on note calls, unresolved references with nested destinations, list tightness after a nested start, and the shared import fixtures. A heading with 65,536 or more `#` no longer panics (#5600, #5620, #5675, #5676, #5686, #5694, #5697, #5741, #5777, #5819, #5853).
- BBCode import follows carve-js: alignment tags, unclosed structure and list starts, unknown tags that never open, tables with no cell, the document's source provenance, and a block tag flattened inside an inline tag reported as `import-element-mapped` (#5611, #5620, #5621, #5665, #5698, #5726, #5757).
- Markdown and GFM import follow micromark where comrak reads differently: named directives, display math indentation, TOML frontmatter, escaped email and `www` links, items after a lazy line, U+007F and ftp URLs, cell reference labels, decoded-key destinations, repeated footnote definitions, and email and bare `www.` links inside text. Input nested past the limit is refused, and unspellable note keys are respelled (#5612, #5621, #5731, #5748, #5766, #5772, #5787, #5790, #5817).
- HTML import ends an element where the HTML parser pops it, places implied elements at the source token that caused them, and names the text node in whitespace diagnostics (#5742, #5762, #5864).
- `from_prosemirror` refuses nesting past the import depth limit instead of overflowing the stack (#5783).
- `carve fmt` and tree writes produce the carve-js escape bytes in many more shapes: braces before tags and mentions, backtick runs, bracket runs past the inline depth cap, line blocks, snippet definition text and chains of closing marks. Losses are reported at the surviving text field (#5635, #5668, #5671, #5672, #5678, #5679, #5690, #5703, #5705, #5710, #5714, #5719, #5729, #5768, #5789, #5792, #5805, #5812, #5815, #5820, #5827, #5859, #5866).
- `carve fmt` output is stable for a braced comment followed by a line break, multiline comment padding, quoted lines inside a node, continuation rows that end in a hard break, and lines after a failed read-back check, and writes a paragraph directly below a term-only description item (#5683, #5684, #5688, #5746, #5835, #5869).
- Parser: a column-0 plus after an open fence or comment body, a mark at the depth cap, and inline notes around an unclosed `^[` or an unmatched `]` read as in carve-js (#5692, #5696, #5706, #5722, #5736, #5744, #5749).
- HTML rendering: an include's authored id no longer reserves note or admonition ids; text a profile degrades writes cross-reference targets and counts toward the derived-text budget, whose loss names the budget; refused captioned blocks are reported as figures; findings on snippet copies point at the definition; `pos.file` survives every render path; output attribute names may start with `_`; and spoiler content lives in `children`, with references resolved in rendered slots (#5607, #5670, #5693, #5745, #5750, #5760, #5763, #5803, #5858).
- `render_diff` compares snippet-expanded trees, profile-degraded blocks and items holding blocks as `render` writes them, resolves each fragment against its whole tree, bounds its alignment work, stays linear on footnote documents, and numbers a positionless tree in occurrence order (#5717, #5724, #5751, #5756, #5758, #5764, #5813, #5823, #5868).
- Lint reads the inline content of snippet definitions and masks attribute and bracket values only where the parse formed them; `carve lint` ends a finding from an included file with its include sites (#5685, #5702, #5861, #5863).
- Markdown export keeps nested emphasis and strong as star runs when text or punctuation separates them (#5825, #5836).
- `carve` checks `--include-root` before it reads any document (#5662).
- Arrows follow the exact spelling table: `-->`, `<--`, `<-->`, `==>`, `<==` and `<==>` render as `→ ← ↔ ⇒ ⇐ ⇔`, one more shaft character gives the long arrow, and `->`, `<-`, `=>`, `<->` and shafts of four or more characters stay text. `carve fmt` writes each arrow as typed. Comparison signs need neither neighbor to be `<`, `>`, `=` or `!`, so `a !== b` and `x <<= 1` stay as typed (markup-carve/carve#8096, markup-carve/carve#8098, #5872, #5876).
- Lint `deprecated-bare-highlight` and `carve fmt` no longer read the `=` in `<=>`, `>=>`, `<=<` or `=>=` as a bare highlight mark (markup-carve/carve#8109, #5877).
- Tree writes keep a multiline code span whole after an ordered-list marker, keep a leading paragraph that a frontmatter fence would shadow, and escape the backticks of a code span that crosses a link (markup-carve/carve#7991, markup-carve/carve#8090, markup-carve/carve#8091, #5874, #5875).
### Improvements

- Smart punctuation has six new long-arrow kinds (`⟶`, `⟵`, `⟷`, `⟹`, `⟸`, `⟺`) in the public tree (markup-carve/carve#8096, #5876).
- `api::parse` no longer builds render label and URL policy defaults it does not use (#5843).
- Render options: opt-in `xrefDisplay` cross-reference forms, `idPrefix` for every emitted id, and semantic `q` spans with `cite` precedence (#5456, #5462, #5467).
- `api::render_view` and `carve ast --view render` expose the resolved tree with snippet origins (#5455).
- Tree tooling: typed `merge_tree` and `carve merge`, version 2 source snapshots and patches, reversible tree patches, `api::render_diff`, declared host node identity, typed annotation ranges, and registered extension declarations on decode, validate and patch (#5458, #5459, #5469, #5483, #5491, #5527).
- BBCode document import returns: `carve import --from bbcode` and the typed `import_document` path (#5532).
- The typed table preservation report returns: assess a tree for each target and render with the assessment in one call (#5531).
- `StreamingSession` renders append-only input and reuses unchanged paragraph HTML (#5460, #5503).
- Lint: `api::prepare_lint` returns a reusable handle, the Stage B rules for inline attributes and bare slash emphasis run, rules come from the pinned spec model, and `carve lint --llms` prints compact findings (#5457, #5479, #5490).
- Typed rendering of inline extension nodes and a generated diagnostic code enum (#5473).
- Shared import fixtures run for every pinned format, with expected failures tracked per format (#5552).
- Unreleased notes include the merges from the previous changelog pass (#5554).
- Writer dispatch uses typed node kinds in place of type-name strings (#5601).
- `api::smart_typography_tree` applies locale-aware typography to prose text, and inline attribute lint reports one warning per unmatched candidate with linear scanning (#5594).
- Rendering, lint, import and formatting cost no more instructions than 0.2.0, and `api::prepare_lint` parses the source once (#5646, #5723, #5739, #5784, #5806, #5818, #5832).
- Dependencies: comrak 1.3.0 and serde_json 1.0.157 (#5808, #5809).

## [0.2.0] - 2026-12-04

Carve 0.2.0 makes carve-rs the Carve 0.2 engine.

### Breaking

- The crate is now the Carve 0.2 engine: the `carve2` crate moves to the root as `carve-lang` (imported as `carve`), its library is `carve::api`, and the `carve2` binary, including the WASI `carve2 call`, is now `carve` (`carve call`). The 0.1 engine, its API, CLI, docs and the `experimental-event-parser` features are removed; `README.md` and `docs/migrating-from-0.1.md` map the 0.1 calls, root items and flags to their 0.2 counterparts, and the migration page lists results measured against 0.1.14 that change. The `fs` feature (default on) still removes every code path that opens a file. Rust 1.89 is the new minimum because comrak 1.2 requires it (#4348, #5230).
- `render --to carve` is gone; `carve fmt` writes the source and `carve flatten` writes it with includes expanded (carve#6946, #4971).

### Fixes

- The `bumpalo` dependency is at least 3.20.4, which fixes undefined behavior when several threads allocate zero-sized types (#5372, #5439).
- `carve lint` and `carve fix` refuse a `--rules` or `--platforms` value of the wrong JSON type instead of linting with the defaults (#5361).
- Canonical writer: escape rounds read references from the tree, the authored-block fallback of C2-W-088, bracket, brace-line, task-pair and hard-break escapes, nested pair and sibling span spelling, glued attribute-line text, table link destinations, ruby text owners, and metadata fields beside frontmatter (#4895, #4900, #4902, #4906, #4973, #4995, #4997, #4998, #4999, #5026, #5056, #5067).
- Parsing and rendering: snippet uses take no attribute line, inline footnote pairing, capped strong closers, caption marks in detached attribute text, task labels, unresolved attributes, comment whitespace, degraded smart punctuation, apostrophe kinds, SVG `xmlns:xlink` and foreign children, heading ids of claimed inline extensions, social badges, `colorSwatch` claims, and extension fallbacks that hold no extension node (#4913, #4933, #4956, #4959, #4979, #4981, #4986, #4993, #4994, #5000, #5003, #5004, #5005, #5006, #5070, #5072).
- Profiles: a snippet definition outside the profile is reported, and tree renders name the profile and the construct (#4894).
- Lint follows the pinned catalog and carve-js: includes resolve references against the including files and count footnotes reached through snippet copies, plus label comments, region slices, duplicate-id chains, fence words and tails, old cell alignment, attribute lines lifted into `lang` or `dir`, nested anonymous divs, case-only cross-references, lone CR, quote fences, footnote bodies, continuation cells and platform tokens (#4923, #4925, #4927, #4929, #4932, #4948, #4957, #4958, #4960, #4976, #4978, #4982, #5001, #5035, #5043, #5052, #5086).
- `broken-fragment-link` accepts the `name` of a rendered `a` element as a fragment target, as the rule row says; `[a](#n1) [b](/x){name=n1}` no longer warns (#4977, #4980).
- Command line: `fix --write` findings go to stdout, an empty URL policy is the default deny list, malformed source bytes still expand includes, `--labels` applies over the English defaults, and a JSON tree on stdin names `<stdin>` in its errors (#4938, #4972).
- HTML import: ranged comments, empty code spans and inlines, images without `src`, a bare `picture`, endnotes sections, labels, NUL, denied link titles, task states, Tiptap tasks, container attributes, emptied items and display math roles (#4896, #4897, #4959, #4984, #4985, #5002, #5024, #5033, #5039, #5041, #5050, #5073, #5087).
- Markdown and GFM import keep the 0.1.14 results for leading thematic breaks, abbreviations, references, comments, inline tags, heading fragment aliases, note order and labels, cell titles, unmatched destinations, image alt HTML, task scope, alert boundaries, angle destinations and code spans after an unmatched backtick run (#4965, #5027, #5030, #5034, #5037, #5044, #5046, #5066, #5075, #5078, #5088).
- Djot import keeps description paragraphs in tight lists, caption tabs, footnote keys, comment spaces, refused attribute lines, definition openers, note heading ids and unresolved reference links (#5025, #5031, #5033, #5050, #5057, #5075, #5085).
- Markdown and text exports keep heading whitespace and gaps, caption hashes, heading slugs, title attributes, headerless alignment, list alternation, bare autolinks and unresolved attributes, and write emphasis runs and underscores only where every reader pairs them (#5029, #5032, #5040, #5053, #5062, #5065, #5071, #5074, #5080).
- HTML, GFM, Markdown and Djot import keep spellable references, footnotes, figures, tasks, source ranges, attributes and 0.1-compatible carriers (#5284, #5283, #5276, #5278, #5274, #5275, #5272, #5270, #5271, #5266, #5267, #5265, #5264, #5262, #5254, #5258, #5251, #5247, #5248, #5246, #5245, #5240, #5235, #5242, #5237, #5238, #5236, #5233, #5225, #5224, #5187, #5200, #5170, #5173, #5172, #5167, #5135, #5151, #5145, #5139, #5138, #5128, #5129, #5126, #5108, #5112, #5110, #5113, #5111, #5107, #5103, #5097, #5089).
- Markdown and text exports preserve list boundaries, inline marks, rendered headings and loss reports, with a bounded derived-text walk (#5227, #5171, #5163, #5134, #5102, #5092).
- The canonical writer keeps escaped labels, list markers, table cells and all sibling loss reports through repair and read-back (#5282, #5263, #5259, #5250, #5165, #5144, #5104, #5106, #5093, #5096).
- Diagnostics report source-owned import and render losses, including reference destinations, nested hosts and the text node a line-ending loss changed (#5281, #5158, #5124).
- Rendering and parsing keep line-block spaces, extension labels, TOC output, table wraps and captions under their owning blocks (#5273, #5269, #5261, #5257, #5252, #5249, #5234, #5232, #5231, #5109).
- Tree reading and the command line handle replacement characters, help and invalid file paths without losing diagnostics (#5228, #5132, #5105).
- MathML fallback text keeps line breaks, and include processing terminates on FIFOs (#5280, #5137).

- Import and writer paths bound repeated work on deep or large documents (#5286, #5296, #5297, #5352, #5412, #5424).
- Line-block and HTML import retain hard breaks, spaces, and accurate whitespace losses (#5287, #5299, #5315, #5321, #5323, #5329, #5332, #5432).
- Import and export preserve references, footnotes, tasks, tables, links, and escaped text (#5314, #5317, #5327, #5328, #5343, #5344, #5357, #5359, #5362, #5367, #5368, #5373, #5378, #5384, #5386, #5392, #5399, #5401, #5402, #5415, #5419, #5423, #5431).
- Djot import retains attributes, headings, references, loose lists, and authored whitespace (#5308, #5311, #5313, #5326, #5356, #5410, #5413, #5427, #5428).
- HTML import retains image captions, language attributes, links, and authored spaces (#5336, #5337, #5383, #5395, #5403, #5411, #5429, #5430).
- Extensions keep claimed captions, marked titles, heading references, and document scope (#5409, #5416, #5420, #5421, #5426).
- The canonical writer keeps escaped delimiters, captions, block boundaries, and source text (#5312, #5324, #5349, #5363, #5364, #5365, #5369, #5374, #5379, #5385, #5404).
- Rendering, lint, and source metadata retain snippet lines, diagnostics, and imported fields (#5309, #5333, #5382, #5398, #5425).
- Djot import preserves caret paragraphs outside tables (#5436).

### Improvements

- Public Rust AST nodes, options, enums, records, diagnostics and extension declarations are non-exhaustive; callers construct them with `Default` or a constructor and assign public fields. `api::ast` re-exports field enums, and `ImportOptions::from` selects HTML, Markdown, GFM or Djot for `import_document` (#5443).
- Owned AST child fields use `ast::owned::Children` with one node kept inline behind private storage; Vec conversion and JSON array output remain available (#4824, #5442).
- Read glued div names, reject inline extension names ending in `-` or `_` and extensions behind an unescaped colon, and consume empty attribute blocks after inline extensions (carve#7271).
- The Markdown, plain-text and ANSI writers are built in as the writer targets `markdown`, `plain` and `ansi`, as `carve::export` and as `render --to markdown|plain|ansi`. The exports read the profile (`ExportOptions::profile`), `render --to ansi --no-color` and `ExportOptions::use_colors` turn styling off, and `export::export_with_report` caps the loss record with `max_losses` (`Error::ExportCapped` under `strict_losses`). They expand snippets, keep custom quote glyphs and link a mention or tag that the social option resolves (#4942, #5028, #5032, #5036, #5054, #5055).
- GFM import reports one `import-assessment` entry per Markdown construct, with `api::Assessment` (`sourceLine`, `fidelity`, `confidence`) (#5051).
- Markdown and GFM import read dollar math with the 0.1 rules under `ImportOptions::math`, JSON `math` and `carve import --math`; by default every dollar stays literal (#5066, #5076).
- HTML import takes a node budget, `Carve::import_document_with_node_budget` (JSON `maxNodes`, `Error::ImportLimit`), and a depth budget, `Carve::import_document_with_budget` with `ImportBudget` (JSON `maxDepth`, `Error::ImportDepthLimit`). `Carve::import_from_with_heading_ids` (JSON `preserveHeadingIds`) keeps the anchors of a published Markdown or GFM page (#5023, #5055, #5064).
- `ImportOptions::labels` drops a tabs or code-group name that an HTML import finds generated from a translated label (#5059, #5060, #5077).
- The ProseMirror bridge saves stock Tiptap content: `mention` nodes, text kept directly in a table cell, and the 0.1 kit's inline nodes (#5063).
- A resolved reference link or image carries its definition's `tooltip` in the tree, next to `href` or `src` (C2-A-115, markup-carve/carve#6973, #4987). HTML output is unchanged.
- An annotation range may carry `data` (C2-A-214), and a tree decoded from an envelope carries the envelope's extension declarations (#4907, #4909).
- `migrate-ast` reads 0.1 trees at the nesting limits and refuses deeper ones early; it accepts comments and soft breaks beside a migrated image role. The tree reader enforces the supplied-tree bounds of C2-A-132 (#4968, #4983, #4992).
- `fmt --from-ast` and `render --from-ast` check a supplied tree's required extensions against the ones registered for the run (#4989).
- Performance: the canonical writer shares its repair parses and read-backs across a document and drops repeated escape rounds, HTML import builds a compact tree the writer reads in place, Markdown import of bracket runs is no longer superlinear, and lint with includes walks the expansion once (#4892, #4910, #4912, #4915, #4916, #4917, #4919, #4920, #4921, #4924, #4926, #4928, #4931, #4996, #5008, #5009, #5010, #5012, #5019, #5068, #5081, #5083, #5091).

### Known issues

- `carve fmt` output, including where escapes go, can differ between engines and may change in any 0.2.x release; pin the exact version where CI runs `carve fmt --check` (markup-carve/carve#6579).
- A task item without text gets an unnamed checkbox (markup-carve/carve#6928).
- HTML import of deeply nested lists takes superlinear time before the depth limit refuses them (markup-carve/carve#7563).
- GFM import can report an autolink as degraded when an unrelated image is present (#5394).
- Render and fmt on documents with many `::: details` blocks still take 5 to 7 times the instructions of carve-lang 0.1.14, with the same output (#5434, #5435).
- Markdown import refuses a code block language containing a comma, such as `rust,no_run`; `--allow-loss field-unspellable` allows the import (markup-carve/carve#7524).

## [0.1.15] - 2026-12-02

Carve 0.1.15 fixes a heading permalink that raw HTML off turned into text, comment runs in list items, and a slowdown on loose bullet lists.

### Fixes

- With raw HTML off, the heading permalink anchor stays a link instead of being escaped into visible text; only authored raw HTML is escaped, as in carve-js (#5293, #5292).
- A valid `{%` comment run inside a list item holds its block-shaped lines as comment text instead of reading them as list items or other blocks (#4316, #4259, markup-carve/carve#5844).
- `to_html` renders a loose bullet list, such as a blank line before a nested list, on its fast path instead of the full parser; a blank before a nested list had made 0.1.14 about 1.7x slower than 0.1.13 on such documents (#4309, markup-carve/carve#6026).

## [0.1.14] - 2026-11-12

Carve 0.1.14 follows the current spec pin, improves public parsing, and fixes layout, inline and import behavior.

### Breaking

- HTML import reads only the canonical `data-carve-*` carriers; `data-djot-*` attributes import as ordinary attributes. Lint suppression no longer aliases `a11y/heading-jump`, and accessibility lint reports `heading-level-skip` (#4195, #4258).
- Lint reports a refused own-line `+` that stands after a block as `refused-continuation-marker` instead of `continuation-marker-refused`; a refused first-block `+` keeps `continuation-marker-refused` (#4201).
- `render_markdown_with_options` returns `MarkdownRenderError` and `try_to_markdown_with_options` returns `CarveWriteError`: a roundtrip carrier the writer cannot spell is an error, and the CLI prints it and exits 1 (#4252).

### Fixes

- A paragraph after a repeated `+` footnote definition is no longer dropped (#4076).
- Block ownership follows the spec's single rule A walk, and the `+` attach rule, list looseness, forward-only `+` markers and the October/November rulings are ported (#3389, #3404, #3464, #3493, #3589, #3605, #3628, #3633, #3669, #3739, #3748, #3775).
- Comment lines, `%%%` spans and erased one-line comments and definitions stay invisible to layout: spans end at their host's boundary, keep their payload columns and no longer split or loosen lists (#3337, #3343, #3344, #3497, #3546, #3593, #3620, #3624, #3634, #3639, #3640, #3644, #3657, #3663, #3670, #3672, #3677, #3685, #3694, #3718, #3735, #3738, #3741, #3745, #3751, #3753, #3756, #3760, #3773, #3782, #3784, #3792, #3795, #3797, #3799, #3800, #3801, #3803, #3813, #3829, #3830, #3837, #3850, #3851, #3852, #3862).
- A `+` attaches to the block its ruling names, skips invisible lines, and a refused `+` stays paragraph text or is escaped (#3339, #3352, #3360, #3558, #3584, #3653, #3689, #3707, #3742, #3746, #3755, #3777, #3796, #3806, #3807, #3808, #3812, #3823, #3839, #3853, #3954, #3955, #4007, #4010, #4017, #4021, #4064).
- Lists, descriptions and fences keep their owner across marker columns, tabs, lazy lines, colon bodies and blank runs; list spans start at the owner column (#3215, #3218, #3220, #3221, #3226, #3229, #3230, #3241, #3275, #3279, #3348, #3350, #3356, #3375, #3396, #3401, #3408, #3436, #3466, #3597, #3618, #3623, #3625, #3630, #3631, #3635, #3641, #3645, #3646, #3649, #3650, #3652, #3679, #3682, #3683, #3684, #3688, #3690, #3692, #3695, #3701, #3712, #3716, #3717, #3724, #3727, #3763, #3780, #3819, #3832, #3848, #3863).
- Task items measure their content column from the separator run, including marker-line sub-lists (#3195, #3553, #3678).
- Footnotes, notes, reference and abbreviation definitions keep their columns, lazy lines and fences, and register only where the clause allows (#3217, #3248, #3274, #3394, #3492, #3503, #3508, #3516, #3614, #3622, #3629, #3636, #3643, #3647, #3648, #3654, #3658, #3659, #3661, #3662, #3664, #3698, #3721, #3725, #3728, #3732, #3747, #3790, #3802, #3834, #3841, #3959, #3960, #4041, #4059).
- Quotes keep lazy text, stacked first blocks, fences and attribute continuations at their depth (#3216, #3270, #3276, #3280, #3284, #3302, #3331, #3345, #3347, #3398, #3409, #3533, #3587, #3655, #3674, #3686, #3715, #3719, #3805, #3811).
- Line block stanzas stay open across lazy lines, list markers and host columns (#3651, #3680, #3697, #3736, #3743, #3963, #3967, #3968, #3969, #3972, #3976, #3988, #3991, #3997).
- Inline parsing follows the rulings on guards, combined closers, bare pairs, brackets, arrows, literal directives, smart quotes and Unicode boundaries; link and image metadata drop bidi controls (#3210, #3211, #3212, #3214, #3239, #3261, #3272, #3273, #3299, #3303, #3334, #3338, #3340, #3349, #3361, #3387, #3457, #3484, #3514, #3529, #3542, #3567, #3575, #3578, #3579, #3592, #3595, #3596, #3604, #3611, #3619, #3637, #3638, #3656, #3673, #3687, #3691, #3700, #3713, #3726, #3754, #3783, #3815, #3833, #3958).
- Tables: continuation and indented rows, cell pipe escapes, delimited header counts, cell span attributes and table captions (#3225, #3250, #3251, #3267, #3341, #3377, #3432, #3511, #3594, #3599, #3603, #3613, #3660, #3696, #3699, #3704, #3706, #3720, #3817, #3843).
- Captions and images: multiline labels, lazy and flush captions, figure-group definitions and promoted image attributes on the AST (#3243, #3288, #3301, #3310, #3332, #3386, #3461, #3463, #3590, #3617, #3702, #3703, #3705, #3709, #3729, #3818, #3835).
- Includes: invalid line ranges stay literal and report, unresolved code includes stay literal, region markers are no records, and render losses name the included file (#3329, #3364, #3527, #3563, #3608, #3609).
- First-line frontmatter opens through the end of the document when it has no closer (#3820).
- Import and ingest: Markdown (pulldown-cmark readings, link labels, references, fence info, HTML comments), HTML (depth limit, ruby), ProseMirror (attributes, note order) and AST JSON readback (#3219, #3235, #3236, #3242, #3300, #3304, #3305, #3307, #3314, #3600, #3602, #3642, #3749, #3762, #3769, #3778, #3781, #3787, #3846, #3847).
- The canonical writer: spans holding their delimiter, empty comment spans, marker-body lists, blocks below footnote lists, and erased-comment columns (#3365, #3581, #3765, #3767, #3771, #3810, #3838, #3854).
- Lint: authoring lint ported and aligned with the other engines; new checks for Markdown habits, overindented openers, sibling markers, glued cell attributes and folded marker lines; the fence indentation rule retired (#3246, #3254, #3357, #3367, #3378, #3452, #3460, #3479, #3541, #3598, #3722, #3737, #3770, #3794, #3840, #3992).
- Performance: linear-time HTML attribute folding, cheaper flank tests and comment scans, and a smaller block-quote stack (#3222, #3500, #3610, #3616, #3710, #3733, #3740, #3786).
- Comment ownership and erased lines keep their containers through definitions, figure groups, spans and lists; quoted continuations, nested fences and `+` paragraphs preserve the authored boundary (#3865, #3867, #3869, #3878, #3880, #3885, #3897, #3905, #3907, #3909, #3910, #3911, #3913, #3915, #3923, #3946, #3948, #3989, #3996, #4001, #4014, #4023, #4029, #4030, #4074).
- Nested lists, definitions and fences keep their content columns and lazy lines, including leading tabs in terms and footnote definitions (#3889, #3908, #3933, #3937, #3926, #3941, #3945, #3956, #3961, #3971, #3975, #3985, #4000, #4002, #4004, #4006, #4012, #4013, #4018, #4022, #4024, #4027, #4034, #4039, #4044, #4047, #4051, #4054, #4055, #4058, #4060, #4061, #4062, #4065, #4069, #4070, #4072).
- Inline and AST positions stay correct across combined emphasis, comments and deep delimiters; formatter escapes preserve a fixed point (#3877, #3890, #3894, #3904, #3896, #3903, #3935).
- Djot and Markdown import retain quote and list ownership; imported thematic breaks retain their character; GitHub alert labels avoid a false lint warning (#3888, #3903, #3904, #3917, #3930).
- Lint reports source-owned fence and refused marker positions (#3922).
- Parser scans and AST walks use less CPU on comment-heavy and small documents, with bounded escape probes and fewer repeated subtree parses (#3880, #3884, #3886, #3889, #3914, #3915, #3974, #3987, #4048, #4050, #4063, #4066, #4073).
- Authored table captions expand abbreviations (#3953).
- Rust AST fields match the final spec pin (#3970).
- Indented verse span openers no longer hang the parser (#3999).
- Task list spans start at their markers, including nested hosts (#3957).
- Bare include quotes retain their surrounding block ownership (#3962).
- Attached fences, colon bodies and quote frames close at the owning host boundary (#4005, #4020, #4031, #4037, #4040).
- The HTML facade preserves thematic breaks and walks text in document order (#4053).
- Footnote and note `+`: losing duplicate definitions, refused note markers, attached blocks, lazy lines and fences keep the owner the walk gives them (#4082, #4084, #4086, #4091, #4092, #4096, #4098, #4099, #4102, #4103, #4104, #4108, #4109, #4110, #4115, #4116, #4119, #4132, #4144, #4153, #4175, #4235, #4243, #4245, #4249, #4254).
- Attached fences and lists: a `+` inside an unclosed attached fence stays code, shifted closers and child fences stay in their host, and siblings survive a refused `+` (#4088, #4095, #4129, #4133, #4134, #4142, #4150, #4151, #4187, #4193, #4200, #4210, #4227, #4236).
- A refused block brace run claims no lines and its follower reads as paragraph text in every host; brace runs are measured in authored columns after each line's quote prefixes (#4127, #4128, #4135, #4143, #4146, #4149, #4152, #4154, #4155, #4203, #4205, #4211, #4212, #4216, #4218, #4223, #4240).
- Comment spans and runs stay invisible or literal in description, quote, note and list hosts, including brace lines inside a comment that closes later (#4085, #4194, #4196, #4206, #4214, #4221, #4222, #4225, #4229, #4234, #4246).
- An attribute line after a first-block `+` is invisible, and one inside an open code span stays code (#4118, #4156).
- Line blocks and colon fences: quoted verse pairing stays in its quote, tabbed verse openers keep their columns, a bare colon opener holds no paragraph, and quote openers among colon fences are tracked (#4121, #4176, #4177, #4179, #4189, #4197, #4204).
- Abbreviations expand in nested inline text and respect word boundaries across inline nodes; a region marker at a list's column ends the list (#4161, #4170).
- Symbol attribute runs merge, an autolink ignores an authored `href`, nested item continuations keep their tab reach, and figure note order, cell cross-reference pipes and link-text brackets follow the spec (#4169, #4174).
- The canonical writer keeps position-free item comment runs together (#4191).
- AST positions for tabbed verse spaces and nested duplicate notes follow the spec (#4244).
- AST spans and parents: item lead comment runs, verse leads, comment closers and quoted note lists keep their columns, and an erased line's parent is the container its own column reaches (#4281, #4284, #4288).
- A line a `+` skips measures its tabs per frame, and the writer keeps a note between two item blocks (#4283).
- An attribute name written twice in different case is one HTML attribute and the last write wins (#4279).
- The canonical writer writes no list boundary before an attribute-led sub-list in a tight item (#4287).
- Lint reports a refused `+` on a losing footnote definition and on an item followed by a kept comment line (#4272, #4290).
- Markdown import drops a destination whose scheme the renderer denies, reports it with a location, keeps footnote-used definitions, and keeps a list tight when only a reference definition sits by a blank line (#4297, #4299, #4300, #4302).
- The ProseMirror bridge blanks denied destinations, and table cells and literal text follow the schema map (#4293, #4296).
- Linting many list items and rendering many footnotes run in linear time (#4277).

### Improvements

- HTML import reports authored attributes it drops from endnote items (#4202).
- `carve trace <file>` and `carve::decision_trace(source)` print the block decision trace (format version 1) from the ownership walk (#3562).
- Table includes select records with `@rows` and project columns with `@cols` for marked CSV and TSV files; `@lines` on a table include gets a lint hint (#3433).
- Markdown import reads GitHub alert blockquotes (`> [!NOTE]` and the rest) as admonitions (#3532).
- The event parser is on by default for public parsing, the HTML facade and the Carve writer, through the new default feature `experimental-event-parser-options`; documents it declines use the established parser, and the public `Document` and option APIs are unchanged (#3171, #3197, #3346, #3449, #3456, #3459, #3465, #3472, #3476, #3480, #3481, #3483).
- The canonical writer writes every thematic break as `***`; the reader still accepts every spelling, and lint hints on the others (#3766, #3779).
- The canonical writer writes native `|=` table header cells, including spanned head rows, and reads braced cell alignment (#3448, #3788, #3825).

**Full Changelog**: https://github.com/markup-carve/carve-rs/compare/0.1.13...0.1.14

## [0.1.13] - 2026-10-25

Task lists gain progress and blocked states. This release also follows import, link destination, table and comment rulings.

### Fixes

- Indented list items stay open after line comments, and one space after `%%` is consumed as the comment separator (#3186, #3179).
- HTML import preserves header rowspans within row groups and empty header alignment; the writer gives empty aligned headers a delimiter row (#3182, #3165, #3184).
- Tabs remain content in empty link destinations. Markdown destinations preserve escaped and unmatched closing parentheses, and HTML anchors inside Markdown link labels flatten on import (#3178, #3168, #3159, #3161).
- The Carve writer chooses literal backslash spelling by reparsing its output (#3169).
- HTML import reads a sole plain `pre` class as a code language and imports integral pixel image dimensions; Djot attributes and GitHub HTML footnotes survive import (#3162, #3160, #3157).
- Markdown conversion reports a dropped title on a fence without a language (#3188).

### Improvements

- Progress `[/]` and blocked `[!]` task markers round trip through AST JSON, HTML and ProseMirror import, and formatting (#3180).

## [0.1.12] - 2026-10-24

Carve 0.1.12 fixes nested container ownership, table spans, and import round trips. The CLI adds controls for alignment, includes, regions, and lint output.

### Fixes

- Quoted and nested list continuations keep the block that owns them, including wrapped attributes, band lines, and a `+` after a lazy line (#3106, #3120, #3124, #3149, #3151, markup-carve/carve#3592).
- Nested descriptions, empty items, and heading-adjacent fences retain their authored boundaries when parsed or formatted (#3112, #3113, #3115, #3116, #3121).
- A quote after a trailing slash closes before punctuation or whitespace (#3114).
- An included heading satisfies a root cross-reference in cross-reference diagnostics (#3119).
- Markdown import keeps bare term markers literal, and Markdown output reports content it cannot preserve (#3122, #3143).
- Djot import preserves heading IDs after collisions and handles repeated IDs faster (#3128, #3130, #3134).
- Table span markers with padding parse consistently, merged cells keep the header cell's alignment, and span marker diagnostics avoid false warnings (#3126, #3136, #3147).

### Improvements

- CLI options control table alignment, include limits, region selection, and JSON diagnostics (#3111).

**Full Changelog**: https://github.com/markup-carve/carve-rs/compare/0.1.11...0.1.12

## [0.1.11] - 2026-10-23

### Breaking

- `carve --safe` leaves includes literal. `carve flatten --safe` and `carve flatten --no-includes` refuse to run with exit 2. Pipelines that flattened untrusted input must choose whether to allow file reads (#2911, #2912).
- Public struct literals need the new `Options.align_tables`, `Options.lint_includes`, `IncludeWarning.included_by`, `IncludeResult.included`, and `LintWarning.file` and `.included_by` fields. The new code-include and lint modes use these fields (#2888, #2890, #2900).
- `IncludeDenial` gains a `NonText` variant for invalid UTF-8 includes. Exhaustive matches need another arm (#2885).

### Fixes

- A quote-prefixed `+` needs one space after each `>`: `>+`, `>>+` and `>> +` read as text (#3065, markup-carve/carve#3421).
- A `> +` on its own line in a list item or description attaches the block at its column (#3069, markup-carve/carve#3421).
- A `> +` on an item's marker line attaches a heading, fence or table at the quote's column, and its refused `+` takes a lazy line like a letter (#3075, markup-carve/carve#3529).
- A stacked `- - > +` or `- > > +` refuses a follower at an outer item's column, so the `+` reads as text (#3079, markup-carve/carve#3421).
- A stacked quote `+` attaches a block at the innermost `>` column and a column-0 quote as a nested quote (#3081, #3093, markup-carve/carve#3421).
- A first-block `+` inside a colon div reads the same with and without source positions (#3083).
- A first-block list `+` in a quote takes no follower the quote does not reach (#3087, markup-carve/carve#3421).
- A quote `+` in an item takes no column-0 block that has left the item; a quoted `- +` ends the quote only when it opened an item (#3090).
- A wrapped attribute opened at a nested item's column ends the list for the outer item too (#3091).
- A wrapped attribute past a description's column is paragraph text, and a list marker below an empty `- +` item starts a list (#3092).
- An unclosed fence-shaped line below a quote opened on an item's marker line is lazy text (#3095).
- Deep quote `+` followers, misaligned `>` below a hosted `+`, and an indented quote `+` fence read as ruled (#3096, #3097, #3098).
- An unclosed fence that a first-block `+` attaches ends at a blank line and keeps an empty last line (#3101, #3102).
- A hosted nested quote with `> +` reads like its top-level twin; a quote after `> +` attaches to a quoted description or footnote (#3076, #3068, markup-carve/carve#3418, markup-carve/carve#3525).
- Description separators below their column: fold a `::` into the open term, keep a separator at the item's content column as item text, and end a quoted item at a `:` on its marker column (#3060, #3078, #2995, markup-carve/carve#3474).
- End a nested item at its marker column under an open term (#3070, markup-carve/carve#3473); open a block below a description list item at its authored base (#3077, markup-carve/carve#3450).
- Column-0 lists stay outside first-block footnotes and descriptions; an empty unterminated nested fence stays empty before a column-0 `+` (#3053, #3072, #3071).
- Continuation markers read only at column 0 or right after a block opener, at relative column 0, and not under an open fence (#2951, #3003, #2938, #2939, #2943, #3022).
- Container ownership follows the spec clauses for quotes, lazy lines, comments, colon divs and duplicate footnotes (#2926, #3014, #3017, #3018, #3021, #3024, #3038).
- Fences in nested containers: host boundary, below-column closers, footnote bounds and folded text (#2879, #2927, #2929, #2932, #3004, #3008, #3016, #3032, #3035, #3039, #3042, #3044).
- List tightness across captions and nested lists; captionable hosts attach in list items (#2881, #2889, #2923).
- A tab-placed sublist starts on a real column, and a stripped authored base counts in codepoints (#2979, #2984).
- Link definitions, tables and paragraphs after invisible or nested blocks in list items and descriptions (#2996, #2997, #2998).
- Authored spans for nested fences and quotes (#3030).
- Includes: refuse a repeated include option, see through a BOM, keep definitions and region markers in place, keep a code include's blank last line, and lint CR/CRLF CSV includes as rendered (#2899, #2906, #2910, #2913, #2914, #2915, #2919, #2922).
- Lint no longer calls a block at a description's content column inside a list item overindented (#3062).
- Markdown import keeps destinations, autolink brackets and pipe escapes as written, keeps items tight above captioned blocks, and reaches a fmt fixed point (#2924, #2931, #2935, #2944, #2950, #2953, #2957, #2964, #2976, #2981, #2982, #3028).
- Markdown migration resolves heading fragments (#2891); BBCode quote attribution reads as ruled (#2920); fmt stays idempotent on a block comment under a term-led item (#2916).
- HTML import's recursive frames fit a 2 MiB stack (#2985).

### Improvements

- `carve fmt --align-tables` and `Options.align_tables` pad table cells to display width (#2888).
- Include a file or region as a code block; a `{table}` csv/tsv code include converts as an authored fence (#2890, #2893).
- Lint follows includes when an include root is given (#2900).
- New lint reports: a bare key one edit from a consumed key, an unclosed fence, ordered-list column traps, list markers and description separators below their column, refused or unclaimed `+` markers, and a wrapped attribute that reaches no block (#2905, #2941, #2962, #2969, #3056, #3057, #3061, #3074, #3080, #3099, #3094, markup-carve/carve#3482, markup-carve/carve#3524).
- BBCode import reports dropped quote user IDs and attribution fields; Markdown import reports case-only fragment rewrites (#2886, #2892, #2894, #2898).
- Faster parsing and rendering for plain text, Unicode text, table rows, list markers, includes with `@lines`/`@region`, and Markdown assessment (#2917, #2930, #2933, #2954, #2961, #2974, #2980, #2994, #3012).

## [0.1.10] - 2026-10-16

### Breaking

- Empty link destinations are real links: `[text]()` and `![alt]()` parse as a link and an image with an empty URL, and a bare `[r]:` line is an empty reference definition. Escape the opening bracket to keep such text literal. AST JSON carries contract version `1.2`, which adds `resolved: true` on a link or image reference use that resolved to an empty definition, an optional root `astVersion` that `--json` writes, and `comment.form` on comments; older readers refuse trees written by this release. `Link` and `Image` gain a `resolved_empty_reference` field that struct literals have to set (#2789, #2851, markup-carve/carve#2878).

- New render loss codes. Markdown, plain text and ANSI output report `table-span-flattened` for each merged table cell; Markdown reports `table-header-row-demoted`, `table-header-row-hoisted` and `table-header-cell-demoted` when it rewrites a header row or cell. `--allow-loss` accepts all four, and a gate that fails on unknown codes has to list them (#2800, #2819, markup-carve/carve#3202).

- `IncludeWarning` carries 1-based `line` and `column` fields pointing at the directive, heading or footnote that caused it, so code that builds one with a struct literal has to set them (#2808).

- The CLI replaces ill-formed UTF-8 in a document read from a file or stdin with U+FFFD instead of refusing it, for render, lint, `fmt`, flatten, merge and migrate. `fmt --write` and `fmt --check` still refuse to rewrite such a file, and an included file holding ill-formed bytes is refused with a warning. Check the encoding yourself if a pipeline relied on the refusal (#2810, #2820, #2832, markup-carve/carve#3212).

### Fixed
- CSV and TSV fenced tables now parse and render, keep each written record on one row, and carry source positions for rows, cells and text. Empty records have no invented spans (#2872, #2875, #2876, #2877, #2878, markup-carve/carve#3239).
- Plain text output writes list continuation blocks at the item content column (#2874).

- Autolinks, cross-references and comments are atomic to the constructs around them: a `]` or `[` inside one no longer closes or opens a link, image, span or inline-note label, a cross-reference no longer pairs its `/` with an earlier one, a `~>` that ends one is no substitution arrow, and a braced closer inside one no longer closes the span opened before it (#2779, #2783, #2809, #2831, markup-carve/carve#3204, markup-carve/carve#3244).

- An emphasis, editorial or braced delimiter followed by a combining mark, a spacing mark, a variation selector or a keycap stays text, including the combined `/*...*/` token, and the writer forces the spelling where a bare one would not read back (#2810, #2812, #2816, #2817, markup-carve/carve#3209, markup-carve/carve#3217).

- Inside an unclosed code fence in a `:::` container, only the innermost container's own closer ends the fence, also after a quote or list item that holds only a comment, an attribute line, or a table row; a block at a list item's content column also lets the fence end at that closer. Comment-retained list items, descriptions and footnote bodies keep a following unclosed fence as code. A colon line of any other width is code; it used to open a nested container, so the rest of the document became code (#2797, #2827, #2839, #2848, #2846, #2854, #2853, #2865, #2870, #2871, #2873, markup-carve/carve#3201).

- A list whose items hold block quotes or containers no longer parses in exponential time: 40 levels took 44 s (#2796).

- An escaped include directive (`\{{ path }}`) stays literal in `render` and `flatten`, and `fmt` no longer adds a brace to `See \{{ a {{ path }}`. A directive that opens on the second of three braces (`{{{ path }}`) now expands, as in carve-js and carve-php (#2780).

- `FileSystemResolver` reads only regular files: a FIFO, device or directory inside the root is denied instead of opened, so an include naming a FIFO no longer blocks the caller (#2786).

- A nested link's destination is content of the label around it, so a `]` inside it closes nothing: `![a [x](/u]) b](/i)` is one image, and `[a [x](/u]) b]{.c}` a span holding the link (#2837, markup-carve/carve-js#3180).

- A `=` after an autolink or cross-reference opens a highlight: the closing `>` is part of that construct and forms no `>=`, so `carve fmt` no longer turns a highlight between two autolinks into text (#2837).

- A line holding many `[x](/u ` attempts no longer parses in quadratic time: a destination scan stops at the first space that no title follows (#2837).

- Markdown and HTML import write an unresolved cross-reference back verbatim instead of escaping its `#`, so it stays a cross-reference, while an escaped `\</#id>` stays literal. Imported `</#id>` text stays literal even when its ID resolves, including Markdown entities that decode to that spelling (#2838, #2840, #2843, #2841, markup-carve/carve-php#3492).

- A quote with one paragraph stays compact when its other children render nothing, such as comments or raw blocks for another target (#2847, #2845).

- Markdown import keeps a strikethrough containing a lone `~`, such as `~~a x~y b~~` (#2849, #2842).

- Inside a `:::` container, a list-item line after a plain paragraph stays paragraph text even when the item carries a comment or attribute line (#2850, #2844).

- Formatting leaves `:::}`, `:::~`, and `:::t` unchanged on code-span continuation lines instead of adding spaces (#2855).

- A definition or attribute line inside a quote nested in a list item lets a following line at the document column start outside the item. A quote on a container's marker line registers definitions and footnotes at its own column, without swallowing a following document-column line (#2857, #2856, #2864, #2858, #2865, #2859, #2861, #2862).

- Lazy lines inside descriptions, terms, notes and marker-line quotes stay with their open paragraph or caption. Outside an item, a below-column heading, rule, table row or quote marker in a description paragraph stays text instead of ending the body. An over-indented quote line under a term stays text, while a quote past an item's content column can open a quote (#2865, #2859, #2861, #2862, #2868, #2870, #2873, markup-carve/carve#3295).

- Carve output writes a lazy thematic break in a description paragraph without indentation, so it reads back as paragraph text rather than a rule (#2868).

- Comments in list, description, quote and footnote bodies stay with their owning container through a matched comment fence; a comment at a container's opener column can end it. A definition-shaped line in a marked footnote quote stays quoted text (#2870, #2871, #2873).

- Source positions on a lazy line inside a list item keep their original columns instead of shifting by the trimmed indentation (#2867).

- The `Wikilinks` extension no longer closes `[[` at a `]]` whose first bracket is escaped, so `a [[x\]](u)` renders the core link (#2775).

- `render_carve` refuses a list nested past the nesting cap with `RenderCarveError::SourceUnspellable` instead of searching for minutes and writing source that reads back as a different document (#2794).

- Markdown output writes a strong around a single italic as one `***` run before a non-ASCII letter (`x ***a***é y`) instead of falling back to inline HTML, and keeps a joined `***` run when an italic wraps a strong inside a word (#2817, #2828).

- ANSI output prints no ` ()` suffix after a link whose destination is empty (#2811).

- `carve merge` treats a rewrapped paragraph as unchanged, and a soft break right after inline markup counts as a space, so removing it is still a change (#2805).

- Djot import keeps definition lists intact: empty root definitions, definitions in quotes and list items, block interruptions in terms, attributes before a following table or fence, literal list markers in terms, container ownership and tight descriptions (#2782, #2785, #2788, #2790, #2801).

- Djot import keeps image alternatives and references: collapsed references across multiline labels, deletion text in alternatives, and reference URL data such as `![a![b](x)](y)`, which it used to rewrite as nested images. A blank line or trailing space dropped from an alternative is reported at its source line (#2776, #2784, #2791, #2806).

- Djot import keeps empty nested task items such as `- - [ ]`, generic DIV classes such as `-x` or `toc`, and leaves an unresolved reference containing NUL literal instead of pointing it at a sanitized heading (#2764, #2769, #2772).

- Markdown import reads an angle autolink as a Carve autolink, keeps the encoded URL of an autolink whose address holds `[` or `]`, and imports a resolved shortcut reference `[foo]` as the collapsed reference `[foo][]` with its definition, as carve-js and carve-php do (#2778, #2803, #2825, markup-carve/carve#3241).

- `carve migrate --from markdown` no longer exits 2 on a reference definition whose title wraps; the uses of such a definition become inline links (#2823).

- BBCode import reads forum quote attributions: quoted names, phpBB `post_id` and Unix `time`, and vBulletin `name;id` (#2802).

### Improvements

- Includes can select a named region between paired source markers, including a region nested inside another. The marker lines are omitted and included content keeps its original source positions. Invalid or missing regions and conflicting selectors produce a warning and leave the directive literal (#2866).

- `carve migrate --from markdown --directory SOURCE --output TARGET` converts a Markdown tree, copies other regular files, skips symlinks and writes `migration-report.json`. Local links to converted files are rewritten to `.crv` where the target resolves; unresolved ones are listed in the report and put the file under review. It refuses an existing target, two inputs that map to one output and an entry that changed after the walk, and removes its staging directory when a conversion fails (#2824, #2832, #2834, #2836).

- Markdown output keeps the angle form `<https://x>` for a URL or email autolink where the same Markdown autolink reads back (#2778, markup-carve/carve#3196).

- Djot image chains with plain, quoted or Unicode labels convert without reparsing each nested label (#2793, #2804).

- Smart quote direction no longer builds a regex, which shrinks a render-only build without default features by about 40% (#2774).

## [0.1.9] - 2026-10-14

### Breaking

- Markdown import reads a `*[TERM]: expansion` line as an abbreviation definition, always on, instead of keeping it as text (#2655, #2662).

- New loss and migration codes. Render losses `carrier-attribute-dropped`, `definition-list-flattened`, `list-style-dropped` and `list-delimiter-changed` are reported and accepted by `--allow-loss` (#2523, #2562, #2624, #2635, #2647, #2648). Markdown and Djot import report `frontmatter-synthesized`, `raw-span-whitespace-trimmed`, `raw-code-fallback`, `carrier-markers-damaged` and `djot-footnote-definition-attributes-dropped` (#2390, #2403, #2408, #2416, #2441, #2662). A gate that fails on unknown codes has to list them.

- AST JSON records `delim` only for `)` and `bulletChar` only for `*`; the default `.` and `-` markers carry no field (#2412).

- The AST contract advances to 1.1: a table records its authored separator row as `separatorWidths`, and readers refuse a contract version higher than their own (#2482).

- `raw_block` carries the attribute line written above it as `attrs`, and `raw_block.content` keeps the payload's authored line endings (#2392, #2501).

- HTML output gains structural hooks: an ordered list with a `)` delimiter renders `data-delim=")"`, and a task list renders `class="task-list"` with `data-task-state` on checked items. HTML import reads both back (#2395, #2463).

- `SmartTypographyMode` has a new `QuotesSource` variant, so an exhaustive match on it no longer compiles (#2459).

- Image alt text resolves ASCII punctuation escapes, including `\|` in tables, so a literal backslash before punctuation must be doubled. Native writers keep the decoded value when formatting (#2365, markup-carve/carve#2782).

- A quoted include path resolves ASCII punctuation escapes, as a quoted attribute value does: `"a\.crv"` names `a.crv`. A backslash before anything else stays path text (#2370, markup-carve/carve#2778).

- The include rename warning's rule id is now `include-id-rename`, renamed from `include-heading-id-rename`. Hosts publish `warning.rule` verbatim, so anything matching the old id has to follow (markup-carve/carve#2772).

### Fixed

- Djot import keeps a source NUL apart from U+FFFD: nested image labels no longer leak shield text, collapsed image labels find their definitions, a reference with a NUL no longer selects a definition holding the replacement character, and implicit heading references with a NUL resolve to the imported headings' IDs (#2721, #2723, #2727, #2753).

- Djot import derives collapsed image reference keys from the image's child text, as Djot does, and reads simple chains of nested image labels once instead of overflowing the stack (#2697, #2742).

- Djot import adds the space Carve needs after a compact or tab-separated DIV opener such as `:::x`, keeps a quote after a multiline attribute line, and keeps the checkbox on an empty task item (#2724, #2729, #2738).

- Djot import keeps a DIV that opens a definition item in the definition body instead of reading it as the term, including when the definition holds a nested list (#2759, #2761).

- Djot import keeps Unicode spacing (NBSP, NEL, em space, U+3000) in a quote as paragraph payload instead of ending the quote or moving its attributes (#2744).

- Djot import keeps literal punctuation in nested image labels (#2748).

- Djot import writes tab-separated task markers with a separator Carve accepts and keeps their DIV boundaries. Literal checkbox markers Carve would read as tasks are escaped (#2755).

- Djot import reports a raw format containing U+0085 and a multiline code span holding a container opener as losses at the source line. The output does not change (#2741, #2751).

- Markdown import keeps the author's `*` or `-` bullet and writes a `+` bullet as `-`. A bullet list directly after another with the same marker takes the other marker, so the two stay separate lists (#2712, #2728, #2756).

- Markdown import follows cmark-gfm when underscore delimiters touch tildes, keeping a rejected emphasis pair literal, and reads destinations with unbalanced parentheses or escaped newlines, including links inside image labels (#2600, #2742).

- Markdown, plain text and ANSI output keep an unused link definition at its source position wherever includes leave that position clear, and Markdown and ANSI blank a denied destination. In tight Markdown list items a paragraph after a closed code block stays adjacent, and a thematic break that would read as a heading underline is written `***` (#2739, #2743).

- A `+` continuation on a blocked table span marker is that cell's content, and a later `<` that widens the blocked cell joins it. Formatting keeps the continuation with its marker, and HTML renders no leading space for it (#2700, #2732, #2734, markup-carve/carve#3151).

- A fence closer written with tabs at a raised fence's column in a list item closes the fence instead of landing below its opener (#2700).

- The parser matches the Carve layout checker at paragraph, definition, table, quote, list and comment boundaries. Note definitions inside nested code stay literal, comments no longer change which block owns the following ones, and code span formatting survives repeated writes (#2722).

- Lint no longer reports list overindent for a fence at a marker-line note's body column after a comment (#2638).

- Markdown export drops the blank line before a code fence that opens an admonition in a tight list item, matching carve-js (#2750).

- Writing Carve source refuses a thematic break in a table cell, at any depth, instead of dropping it and writing an empty cell (#2693).

- A fence closer below its authored base is measured after the line's available prefix: a matching run closes the fence and a shorter run stays payload (#2684).

- Plain text blanks a denied destination in an unused link definition and reports one `destination-denied` loss (#2692).

- Markdown import preserves HTML code payloads, nested markup and native code where source readback succeeds. Raw HTML fallbacks report their effect on other targets and profiles (#2441).

- Keep adjacent verbatim spans separate when a payload ends in a backslash, including empty siblings and transparent wrappers. Normalize CR and CRLF before spelling blank verbatim lines in line blocks (#2444).

- Markdown fragment links to headings with hard breaks use GitHub’s text anchor (#2438).

- Markdown export preserves terminal hard breaks and hard breaks in headings with inline HTML. A break-only paragraph stays a paragraph in GFM readers (#2425).

- Markdown code spans preserve significant edge spaces. Empty spans and payloads containing tabs or newlines use an inline HTML fallback that preserves the code text (#2434).

- Document `source_len` and JSON `srcByteLength` count the original UTF-8 input before BOM, NUL and line-ending normalization. Source-length limits and authored provenance use that same input length (#2432).

- List-item code fences keep blank and indented payload after a continuation marker that attaches nothing (#2431).

- HTML code-block import keeps sibling text, omits active payloads and reports discarded child markup, comments and attributes (#2423).

- Markdown export uses a safe tilde fence for headers and labels containing backticks (#2419).

- Formatting pairs label brackets with verbatim reference source, keeping enclosing links and spans intact (#2417).

- HTML import reports discarded code-span markup, attributes and comments, and removes active subtree text. Pipe-cell line breaks are folded only when writing source (#2415).

- Formatting preserves literal backslashes in cross-reference targets. Targets with no source spelling are refused. The reader keeps form feed in a target, matching the grammar and the other engines (#2413).

- Ordered-list formatting and HTML import keep adjacent alphabetic and Roman lists separate. A hard list boundary also ends the dialect lookahead (#2399).

- A profile that denies raw blocks but allows code blocks keeps the escaped payload in a code block, including its format, attributes and line endings (markup-carve/carve#2801).

- With raw HTML off, an escaped raw block renders as a code block whose language is the raw format, and keeps its attribute line (#2387, #2392).

- A soft or hard line break counts as whitespace for smart quote direction, and a quote after a dash or before closing punctuation follows the ruled direction. Formatting keeps the punctuation that decides a quote's direction unescaped (#2398, #2448, #2460).

- Braced spans no longer close at an escaped delimiter, inside a link destination or inside a bracket label (#2397).

- List items, descriptions and notes end where the spec says: a below-column or band line that no open paragraph at the deepest frame takes closes the list, and empty nested items keep their own level (#2429, #2464, #2468, #2479, #2489, #2555, #2570, #2652, #2671).

- Code fences inside list items, definition terms and notes keep their authored column, payload and closer, including tab-authored fences, unclosed fences and fences at the content floor (#2518, #2527, #2531, #2534, #2537, #2540, #2541, #2543, #2547, #2553, #2563, #2575, #2640, #2656, #2658, #2670, #2674, #2681).

- Quoted items and colon containers keep ownership across closed colon blocks, comments, literal payloads and root-column definitions. `> +` and `[^a]: +` read as first-block forms (#2506, #2512, #2515, #2519, #2535, #2542, #2548, #2654).

- Parser waves bring block ownership, comments, fences, note openers and inline spacing level with the spec corpus at each pin (#2576, #2588, #2590, #2596, #2599, #2613, #2618, #2629, #2648).

- An empty quote takes no caption, and the writer leaves the following literal `^` unescaped. Display math on a list marker line with a caption becomes an equation figure (#2480, #2488, #2564).

- Tables: a span never covers another cell, `|< |` is an empty left-aligned cell, an explicitly delimited row of blank cells is a row, and continuation text joins the cell the span walk resolves (#2626, #2651, #2660, #2664).

- Formatting keeps quoted attributes inside inline scopes, multiline inline code, verbatim continuations, footnote paragraph breaks and emphasis braces before a trailing escaped space (#2400, #2481, #2483, #2484).

- HTML, Markdown and source output keep authored private-use characters when every internal marker slot is occupied (#2495, #2496, #2509).

- Markdown export keeps link and image titles, including attribute-only ones, escapes brackets in link labels, carries attributes on inline HTML fallbacks and keeps literal image alt text (#2382, #2383, #2424, #2494).

- Markdown export tells a deletion from a strike with a class, keeps nested emphasis intact and indents a footnote's later blocks so they stay in the footnote (#2427, #2493, #2521).

- Markdown import decides front matter by a typed opener or a mapping-shaped body, and accepts a closer with trailing spaces or tabs (#2390, #2411).

- Markdown import keeps a line-ending form feed or vertical tab, an ordered list's `)` delimiter, code newlines after an unwound frame, GFM autolinks and a percent run with one escape. A raw span ends at the tag the importer recognized (#2396, #2402, #2442, #2445, #2458, #2524).

- Markdown import reports dropped destinations, language tokens and leading whitespace from a decoded reference as `structure-unspellable`, and leaves FTP and uppercase protocol links unassessed (#2436, #2450, #2469).

- Markdown import drops a definition an imported link consumed. Roundtrip Markdown export writes resolved links as native references (#2631, #2662).

- Djot import keeps delimiter and brace boundaries, escaped closers and percent runs literal where Djot does (#2381, #2391, #2404, #2420, #2426, #2452, #2454).

- Djot import keeps attribute values, invalid and empty attribute groups, escaped attribute words and multiline comment runs as Djot reads them (#2406, #2410, #2414, #2437, #2477).

- Djot import keeps block, quote, list, footnote and table ownership, table captions, empty footnote bodies, image alt text and attributes across blank and quote boundaries. Footnote definition attributes no longer style later content (#2416, #2433, #2461, #2476, #2538, #2544, #2558, #2599, #2683).

- HTML import keeps an authored heading ID carried through export, restores abbreviation and reference definitions from carriers, and recovers contradictory footnote carriers as numbered notes (#2485, #2500, #2523).

- HTML import restores raw HTML carriers only in roundtrip mode, keeps a carrier's text payload, and roundtrip export escapes the payload. `raw-format-dropped` is reported with roundtrip on or off (#2492, #2517, #2520, #2556).

- The conversion report covers hard breaks flattened in table cells and discarded short-caption fields (#2428, #2430).

- The ProseMirror bridge reports a table continuation row as the declared `cell_wrap` loss (#2678).

- Two include options with no space between them, as in `{{ path @shift:1@lines:1-8 }}`, both apply. The second was read as part of the first one's value, which warned `include-unknown-option` and left the directive literal (#2363, #2364).

- `{{ path#section }}` and `{{ "path"#section }}` resolve: a section name needs no whitespace in front of it. A name that selects nothing warns under `include-section` (#2356, #2360, markup-carve/carve#2773).

- A directive naming two sections warns under `include-selection-conflict` and stays literal instead of dropping the second name (#2356, #2360).

- Formatting a table image keeps the escape on a pipe in its title, so the cell no longer splits and the decoded title is preserved (#2369).

- An imported table footnote keeps its identity under a collision-free label, while an unresolved reference, code, HTML and an image description keep their contents (#2371).

- An escaped pipe keeps its table cell boundary across Djot import and Markdown export. Markdown import drops the table-only escape from autolink and raw HTML payloads and recovers an escaped email autolink (#2374).

- Djot import keeps opaque content opaque: autolink labels survive footnote aliasing and delimiter conversion, a fence keeps its code and owner, a reference-definition value stays literal, and URLs keep IPv6 brackets, raw backslashes and Djot's email priority (#2376).

- Markdown wraps an editorial comment in the span the HTML target uses instead of dropping it. Plain and ANSI keep their output and report one `editorial-comment-flattened` loss per comment, which `--allow-loss` accepts (#2378, markup-carve/carve#2791).

### Improvements

- Opt-in roundtrip export (`--roundtrip`, `Options::with_roundtrip`): HTML writes the named carriers and Markdown brackets element-less containers, attribute lines, definition lists, captions and list styles in comments. The importers read them back (#2439, #2465, #2471, #2473, #2478, #2516, #2526, #2562, #2635, #2647, #2650, #2676).

- `quotes-source` smart typography keeps source quotes while dashes, ellipses and symbols stay typographic (#2459).

- Nested braced emphasis parses, formats and imports from HTML, Markdown and Djot (#2462).

- Markdown migration reports construct fidelity with `line:N` paths, so fully assessed input passes the loss gate (#2386).

- Table continuation lines are kept as `cell_wrap` markers and `cellWraps` offsets, so a continued table formats to itself (#2675, #2679).

- Djot import scans structural prefixes once per line, and short inline words skip the full inline parser setup (#2401, #2508).

- Lint reports a `^` or `<` table span marker that resolves to no span under `table-span-marker-blocked`, at the marker's own line and column. A marker under a shorter row reports that no cell is above it, and a pipe in a code span or a lone CR line break no longer hides the marker of a continued row (#2760, #2765).

- An authored `{#id}` on a footnote reference replaces the generated `fnref` ID, and the backlink follows it. HTML import matches a backlink by its target (#2700).

- AST `cell_wrap` nodes and `cellWraps` entries carry `col`, the column a part was written in, and a source position at its `+`. The Carve writer puts each part back in its column and refuses two parts naming one continuation cell (#2701, #2745).

- A fence after a blank definition term, or on a list or definition marker line, no longer parses the whole document above it to decide whether it folds into a paragraph (#2699, #2754).

- Deeply nested Djot image labels with escaped brackets stay on the bounded import path (#2746).

- Swatch rendering bounds its class checks to the extension prefix, Carve writing and heading import use hash membership for large attribute lists, and HTML import indexes backlink names and sibling positions (#2357).

- Footnote lookup uses lazy target counts, subtree intervals and membership sets. Cleanup, empty-code settlement, nested-span repair and blank-row removal run in linear passes (#2362).

- Djot import precomputes closing brackets for footnote masking and indexes delimiter ranges by family. Repeated thematic breaks, parenthesized list markers and unfinished image or quoted-link destinations no longer rescan earlier lines (#2374, #2376).

## [0.1.8] - 2026-10-06

### Compatibility and migration

With the new engine, lint existing documents before deploying their output.
`fmt --migrate` repairs unambiguous case-only reference misses. Review changes
to collapsed link text and image alt text; include selectors, glossary
references and external fragment links need manual review. See the
[migration guide](https://github.com/markup-carve/carve-rs/blob/main/docs/cli.md#exact-case-reference-migration).

### Breaking

- `try_to_carve_with_options` returns a `CarveWriteError`, which carries the profile violation it already reported and the writer's own refusal beside it. A caller that names the old error type has to widen it; `to_carve` stays infallible (#2333, markup-carve/carve-rs#2326).
- A glossary reference matches its term exactly and links to the matched entry. Glossary ids preserve case, so two terms differing only in case take two ids (#2325, #2327, markup-carve/carve#2739).
- A render that blanks a denied destination scheme reports one `destination-denied` loss, so a checked render of `[x](javascript:alert(1))` refuses what it used to pass, and `--allow-loss` does not accept the code. The emitted value does not move: `href=""` is what it was. `RenderLossError` now reads "render would lose N nodes" rather than "render would drop N raw nodes", which was already wrong for `ruby-flattened` (#2243, markup-carve/carve#2679, markup-carve/carve#2681).
- Heading cross-references, numbered caption and equation references, and collapsed
  references that fall back to heading text now compare case exactly.
  Link-definition labels, footnote labels and include fragment selectors already
  did in the previous published engine.
  Case-only mismatches no longer resolve (#2320, #2321, markup-carve/carve#2732).

- Includes rename colliding explicit ids on any element, and each later
  occurrence takes its own least free suffix. References written in the same
  inclusion follow the rename (#2311, markup-carve/carve#2729,
  markup-carve/carve#2732).

### Fixes

- The upgrade guide distinguishes newly exact lookups from labels that already
  matched case exactly, and explains migration limits. Tests keep case-distinct
  numbered captions and equations separate (#2346).

- AST patch creation interns subtree comparisons once, and patch replay updates a private tree in place. Provenance ancestry and envelope extension checks avoid repeated scans (#2345).

- A single pipe carrying row attributes stays paragraph text instead of
  panicking during the table check (#2341).
- `carve --carve` and `carve fmt` refuse instead of aborting when the writer cannot spell a tree. A list one level past the nesting cap whose deepest item holds a code fence exited 101 on valid input; both parse-path targets now print a diagnostic and exit non-zero, the way `--from-json` already did (#2333, markup-carve/carve-rs#2326).
- A flush-left line below a nested item whose lead ends in a closed code fence or raw block folds into the outer item, and one below a lead ending in a heading, a one-row table or a comment leaves the list. A folded fence line takes the lazy sentinel, so the info string on it opens no block (#2332, markup-carve/carve#2734, markup-carve/carve#2741).
- `carve lint` reports a reference image with no matching definition under `unresolved-reference-link`, the rule that already covered reference links, under no new rule id (#2336, markup-carve/carve#2740).
- `carve fmt --migrate` rewrites a reference image's case-only label the way it rewrites a link's, so `![a][Label]` migrates with `[a][Label]` (#2330, markup-carve/carve#2322).
- A quoted attribute value, a quoted class value and a quoted link, image or reference-definition title double a backslash only where the re-parse needs it, so `t\zu` is written back as authored instead of carrying an escape the reader discards (#2224).
- A list table keeps its grouping label and its pipe table on the Markdown, plain and ANSI targets, since the HTML carrier rewrite reaches the HTML target alone (#2225).
- HTML import reads a literal reference-shaped tail before pairing brackets, so a superscript or subscript opener stops pairing with the tail's closing bracket and the span re-reads as itself (#2225).
- `carve lint` reports `list-item-block-overindented` once at each block's opener rather than per line, keeps a continuing table or quote on one finding, and leaves an aligned opener unreported when only a later continuation is overindented (#2226, markup-carve/carve#2643).
- An overindented quote marker after a fence opened on a list item's marker line stays literal item text, and the item's indentation base returns once that fence closes, at every nested quote level (#2228, markup-carve/carve#2627, markup-carve/carve#2658).
- Emphasis inside a link label keeps its own scope where the surrounding span uses the same kind, so the label is neither flattened nor reported as a loss; same-kind nesting within one scope still reports (#2229, markup-carve/carve#2522).
- A lazy line inside a closed quoted comment keeps its indentation, so a comment's content and the canonical Carve output agree with the other two engines (#2231, markup-carve/carve#2663).
- A canonical empty footnote or definition body draws no unattached-attribute warning, and list padding before a `>` adds no fence-indentation warning (#2234, markup-carve/carve#2663).
- Djot import pairs emphasis by Djot delimiter ownership and reads orphan attributes, empty definition fences, image alt text and reference links in their own contexts, while code, destinations and fenced metadata stay opaque and a paragraph boundary stops delimiter matching (#2235, markup-carve/carve#2522).
- A Djot code fence stays opaque where ordinary prose precedes an indented fence, Djot's numeric, single-letter and Roman list markers are read as markers, and a quote inside a list keeps the item's ownership while a shallower blank line discards exited quote context (#2236, markup-carve/carve#2522).
- A reference definition publishes its positions in the original input, so a CRLF line ending or a leading BOM no longer shifts its span; footnote definition columns follow the same rule (#2239).
- A denied destination's loss message names the sink: "Blanked a denied destination scheme" for a link or an autolink, "Blanked a denied image source" for an image, with no target suffix, since the target is already its own field (#2246, markup-carve/carve#2686).
- Canonical Carve output keeps the parentheses and backslashes of a denied URL scheme, so formatting no longer changes the destination it parsed; the presentation targets keep their destination filtering and loss reports (#2248, markup-carve/carve#2685).
- Link, image and collapsed heading references resolve inside plain and quoted line blocks (#2249).
- Renderers refuse a tree past the depth ceiling in a citation definition, an extension summary, a short caption and a caption on a figure table (#2242).
- Tables keep multiple bodies, intermediate body headers, empty bodies and per-body row-header counts through parsing, canonical source export and HTML rendering, using positional source attributes. Authored conflicts are kept and partition loss is reported, an explicitly empty body stays distinct from an absent one, decimal column widths keep their precision, and a simple partition omits `rowHeadColumns` when no count is authored, matching the JavaScript and PHP ASTs (#2273, #2274).
- HTML import keeps every empty `<tbody>` as a body boundary, canonical export keeps an imported table's ID and classes when it adds column or row-group metadata, and table-attribute loss is still reported when every row is blank and dropped (#2275, #2278, #2279).
- References resolve in authored AST children, including ruby content, short captions, block-cell tables, figure images and extension fallbacks (#2253).
- Literal definitions in quoted and list-contained verse are preserved, including lazy continuations and attached opaque spans, and a colon closer inside a closed code or comment span stays inside verse, matching the executable spec (#2253).
- An indented matching comment closer ends the comment inside a colon fence, so definitions that follow stay outside the container (#2256).
- A named colon fence with invalid opener metadata stays a container with its children parsed and reports `fence-title-syntax`, instead of reaching the page as text. A bare tab title is dropped so the tab falls back to its name, Djot migration keeps the rejected opener text, and `to_carve_patch` offers a format that would drop the metadata for review rather than as an edit (#2260, markup-carve/carve#2693).
- Citations skip an invalid `@` in prefix text so a later valid key matches, honor backslash escapes before `@` and the suppress-author `-`, and require the locator comma to touch the key, so `[@a , p. 4]` stays literal as in the other engines (#2267).
- HTML import keeps separate paragraphs when an unwrapped div exposes them inside a list item. Text separated by a code block remains tight (#2302).
- Roundtrip import collapses layout whitespace exposed by removed empty inline elements and preserves an empty definition term as raw HTML (#2302).
- Safe and semantic import drop and report an empty term while keeping its definitions in document order. Canonical source export refuses an empty definition term instead of writing invalid Carve (#2302).
- An included automatic heading id carries the assembled document's number rather than the included file's, so the same heading included twice no longer collides (#2315, markup-carve/carve#2729).
- `carve lint` stops checking a fragment link that never renders, so a link inside a construct the target drops reports nothing (#2314).
- A flush-left line folds into the body its nested list holds instead of ending the item (#2318).

### Improvements

- List-table spans and imported table groups are indexed rather than rescanned (#2331).
- Borrowed HTML table cells allocate less (#2338).
- `render_html_owned` and `render_html_owned_with_options` render a caller-owned document without cloning its tree, and the profile and loss-report facades take ownership of the temporary documents they already held (#2242).
- A run of adjacent top-level reference definitions renders from source to HTML through the layout scanner instead of the full AST pipeline, cutting the allocation that run requested by 84%. Hosted definitions and runs the shared grammar refuses keep the existing fallback (#2240).
- Definition collectors and the layout scanner reuse the destinations, titles and attributes they already parsed, and reference lookup borrows a key already in normalized form. Parsing 4,096 definitions and references makes 135,907 allocation requests rather than 160,473 (#2241).
- `carve --version` and `carve -V` print `carve-rs <version>` and exit 0 (#2270, #2271).
- Parsing stops re-reading what an enclosing level already scanned: verse ownership and position geometry, quoted fence closers, nested colon bodies, list marker tails, fence lookahead and wrapped attribute lookahead are each computed once. One parse of nested closed colon bodies allocates 4.8 MB rather than 11.5 MB, and 1,024 quoted opener lines take 18,488 prefix checks rather than 1,067,064 (#2253, #2256, #2257, #2283, #2285, #2286, #2291).
- Citation parsing caches bracket matches, rejects impossible groups before scanning their contents, and builds no bracket map for a short citation, so unmatched brackets and nested rejected groups no longer rescan the same text (#2263, #2266, #2268).
- HTML rendering writes container, quote and list children into the caller's buffer, borrows table data, plans table spans once per table and skips cloning a tree that preparation cannot change. Rendering 192 nested quotes requests 352 KB rather than 29.7 MB (#2281, #2282, #2283, #2285).
- ASCII heading IDs skip Unicode transforms and an unused heading ID reserves its base name once, cutting allocation requests for 1,024 unique headings from 6,316 to 2,220. Text escaping and borrowed inline rendering stop rescanning plain prefixes, and plain Unicode paragraphs and lines with trailing spaces take the borrowed source-to-HTML path (#2272, #2277, #2280).
- A failed inline scan stops re-reading the text it already rejected: a malformed autolink ends at its first invalid byte, an invalid cross-reference target is refused before its attributes are read and its range remembered, and an eligible combined-emphasis closer is indexed by bracket run. Target syntax, delimiter fallback and source positions are unchanged (#2297).
- `carve lint` reports `broken-fragment-link` for a `[text](#id)` link, inline or through a reference definition, whose fragment matches no id in the rendered document, with a case-only near miss naming the real id. Bare `#`, `#top`, cross-file links and URLs are skipped, as are `#ref-` and `#cite-` fragments when citations are enabled, and the rule stays silent under any other extension. Render output is unchanged (#2300, markup-carve/carve-js#2497).
- A cross-reference whose id exists on an element it cannot reach names that element kind and suggests the `[text](#id)` form (#2300).
- Repeated attribute folds, class and key emission, and abbreviation lookup are indexed rather than rescanned, so 4,096 consecutive classes, inline key blocks or block attribute lines no longer cost quadratic time. First-slot order, last values, class order, abbreviation boundaries and positions are unchanged; ordinary prose throughput is not improved (#2299).
- An include selects a block by its explicit id (#2311, markup-carve/carve#2727).
- Repeated braced closer and substitution scans are bounded rather than repeated, so a run of failed braced closers no longer costs quadratic time. Output is unchanged (#2317).
- A nested list line's indentation is measured once per enclosing level instead of about eleven times, so the indent scanning a line at depth 200 costs falls by 2.71x, counted rather than timed. Output is unchanged, and the cost is still quadratic in depth (#2324, #2301).
- Repeated scans are indexed rather than repeated across AST merging, batched
  reparsing, linting and code spans: AST merging indexes identity hints and
  concurrent additions instead of rescanning sibling lists and interns
  structural fingerprints once per tree, batched reparsing assembles the
  source once and indexes edit boundaries when retaining node identities,
  lint warning positions use indexes or advancing cursors instead of counting
  source prefixes, and empty code spans choose their backtick runs in one
  suffix pass and assemble the output once (#2341).
- HTML conversion and destination filtering allocate fewer temporary URLs (#2351).

## [0.1.7] - 2026-09-29

### Breaking

- A `footnote_ref` spells its target as `label` on the wire, and a reference carrying no target is refused (#1849, #1853).
- A citation item spells its own mode on the wire: `Citation` grows `mode`, and `CitationGroup::integral` becomes a method (#1860).
- A display equation carries its label and its number (#1862).
- `RenderLoss.format` is optional, and a checked render result carries totals by loss code (#1859, #1868).
- `Document` implements `Drop`, so field moves, by-value destructuring and struct update syntax no longer compile: borrow the fields, or `std::mem::take` a mutable document (#1887, #1916).
- The raw-keep report names a non-handler injection sink `injection-sink`, the spelling the spec and the other two engines use, not `active-content` (#1881, #1883).
- `HtmlImportOptions.max_depth` cannot raise HTML import past the 128-level `MAX_HTML_IMPORT_DEPTH` ceiling; a lower value still narrows it (#1907).
- Markdown conversion gains fallible `try_markdown_to_ast`, `try_markdown_to_carve` and `try_migrate_markdown`; the older entry points panic where excessive nesting or the canonical writer prevents conversion (#1875, #1877, #1884).
- The CLI rejects a non-UTF-8 argument as a usage error naming the argument, exit 2, instead of panicking with exit 101 (#1834, #1835).
- The HTML importer reads an empty mark carrying attributes as an empty span holding them, reversing the choice #1734 made (#1807).
- A link tail holds no whitespace before its closing parenthesis, so `[t](a )` reads as prose (#1809).
- A generated-content `:::` kind parses as a directive rather than an admonition (#1871, markup-carve/carve#2225).
- Every empty block container renders one blank HTML body line (#1841, markup-carve/carve#2184).
- `BlockNode::Section` and `TableCell.blocks` extend the public AST, so a downstream exhaustive match and a `TableCell` struct literal need the new variant and the new field (#1976).
- Escaped spaces and preserved line-block columns are `non_breaking_space` nodes, and U+E000 is literal content in every field (#1981).
- A tree stored under the old U+E000 marker emits that character raw into HTML, with no error and no version signal, because the AST contract stays `1.0`; reparsing the source is the only remedy (#1981).
- `TableRowGroups` adds `head_attrs` and `foot_attrs`, so a downstream struct literal initializes both to `None` when unused (#1989).
- `Table.row_groups` becomes `Option<Box<TableRowGroups>>`, keeping section metadata off every block node (#1989).
- The render-loss `code` enum is closed at the two codes that name a whole dropped node, so a consumer matching `table-section-attributes-dropped` no longer sees it and `--allow-loss` takes two names rather than three (#1994).
- A discarded table section attribute reports as `field-unspellable` on the conversion-diagnostics channel instead (#1994).
- HTML import writes a link's or a span's edge whitespace outside the construct, so `<a href="/x"> x</a>` imports as a space ahead of `[x](/x)`; whitespace-only content and a no-break space stay inside (#1999, markup-carve/carve#2361).
- The canonical writer always escapes an unpaired `[` or `]` among the text brackets a construct writes between its own brackets, and a `(` directly after a bare `]`. Rendered bytes change; the tree that output rereads to does not (#1995, markup-carve/carve#2357).
- Code block content is the literal payload text, so `"a"`, `"a\n"` and `"a\n\n"` stay distinct through AST JSON, and an empty fence holds no newline whichever thing ended it (#2191, #2195).
- Canonical writing reports `field-unspellable` where it has to add a payload break an unterminated fence did not have (markup-carve/carve#2603).

### Fixes

- A node pulled in by a sliced include reports positions in its own file's coordinates (#1783).
- List items, table rows and cells, definition terms and citation items carry `pos.file` (#1786).
- A fenced code block inside a description body carries a position, so the description and the list around it reach the fence's closer (#1837).
- A reference definition reads its destination the way an inline link tail does, with the trailing attribute block read after the destination and the title (#1792).
- A destination that reaches whitespace with an unclosed parenthesis is refused instead of publishing an unbalanced `href` (#1794).
- Emphasis pairs where the source pairs it: a form feed is content in the bold-italic guard, a bare delimiter is refused against a tab as against a space for `/`, `*`, `_`, `~` and `=`, and a marker pairs inside one bracket run rather than across a link's brackets (#1810, #1811, #1814, #2161, #2169, #2173, #2179).
- A combined emphasis token's trailing attribute block is written on the outer `<strong>`, which the HTML renderer used to drop (#2174).
- A `::` line with an empty term and trailing whitespace folds into an open description body, and a comment or a definition past a term's column folds into the term (#1815, #2058).
- A fence closer counts only at the fence's authored base or its container's column, and a nested fence ends an outer one and a quote's lazy continuation (#1816, #1821, #2067, #2068, #2078).
- A fence below an item's content column keeps its payload rather than handing it to the container above, and fences inside quoted lists and footnotes no longer absorb the unmarked lines below them (#2079, #2083, #2084, #2113, #2116, #2117).
- A fence in a list item or a description body interrupts the open paragraph only when a closer is written in that body at the content column; indented fence payloads and quoted container fences keep their shape through the same reading (#2118, #2121, #2123, #2124, #2148, #2170, #2180, markup-carve/carve#2550).
- A colon closer is measured from its authored base, a description body ends at a fence run below its column, and a definition placeholder stays out of verbatim content (#2089, #2092, #2095, #2099, #2104, #2119).
- A comment stops reviving a list item with no open paragraph, and keeps its payload indentation past the host column through both parsing and formatting (#1951, #1955, #2109).
- A comment places the list content below it from its opener column, even when opened on a marker line or below the item column, pairs its delimiters in three more hosts, takes the same trailing-comment reading in a container label as everywhere else, and is bounded at the bracket run holding it (#2111, #2113, #2122, #2144).
- A comment in a marker-line nested list resumes collection at the enclosing body's content column rather than the child's, which used to flatten child blocks and leave some parent blocks too deep; descendant columns survive a line comment (#2147, #2150, #2155).
- A `%%` line drops trailing ASCII space and tab from its content and consumes one leading space or tab as the separator, in the block, inline and verse readers alike, while a `%%%` block body keeps its bytes (#2158, #2160, #2164, #2178, #2197, markup-carve/carve#2530, markup-carve/carve#2535).
- The canonical writer emits nothing after the marker for a comment that is empty once trimmed, and a no-break space or a vertical tab survives either way (#2160, #2178).
- A `+` at a column no container's marker column names is ordinary text: a column-zero marker before indented prose attaches nothing, and a marker below a nested item's content column or one column left of an in-item quote's marker stays literal (#1980, #1982, #1987, markup-carve/carve-php#2470).
- An indented block opener under a term, a nested quote or a list item folds into the text it sits in instead of opening, at every depth, and a retained marker below the content column stays text (#1847, #1930, #1940, #2041, #2101, #2120, #2127, #2128).
- A block below a nested list stays out of the item above it instead of arriving as lazy continuation, a blank in a sibling sub-list no longer loosens the outer item, lazy code payload after a below-column comment survives inside nested list items, and a marker-line block that leaves nothing open ends its item (#2130, #2141, #2146, #2152, #2183, #2185, #2192, #2193).
- A raw or code payload keeps its own shape: a zero-line and a one-blank payload stay apart in every host, an empty raw payload is written back empty, and blank lines inside a payload survive (#2153, #2157, #2159, #2163, #2166, #2167).
- ANSI output preserves every code payload line, including trailing blank lines, and a dropped-target raw block takes no line (#2168, #2172, #2177, #2186, markup-carve/carve-js#2357).
- A class key-value folds into the class slot and is written back spellably, and an empty or refused class value is dropped (#1977, #1983, #2054).
- A structural base class merges by whole author entries and is written ahead of an engine-minted attribute and behind the author's own slots, and child attributes survive inside emphasis spans (#2056, #2057, #2060).
- Unquoted attribute values reject pipes, backslashes and quotes while preserving Unicode whitespace as content, and formatting quotes a value containing a backslash (#2064, #2065).
- A container an extension declines keeps its id, its key-values and the author's own classes, since the decline is asked before the carrier rewrite rather than after it (#2066, #2125).
- A container's `[label]` publishes its inline content rather than authored text, and the HTML importer lifts a label carrying markup back again (#1823, #2038, #2053).
- A span's text reaches a heading's slug, a folded term's part-boundary soft break is placed, and a no-break space stays visible in an unresolved reference's literal source and in a heading reference key (#2074, #2080, #2184, #2188, markup-carve/carve#2604).
- A quoted fence or container title is read with no escape mechanism, so an authored backslash survives and an escaped quote cannot extend the slot (#1946, #1949).
- A caret beside a brace is escaped only where dropping the escape would change the reread tree, so `{^`, `^}` and `x{^y` are written as authored (#1950, #1955).
- The canonical writer leaves a run holding an empty code span to the escape search, scans lone brackets through the nodes carve-js scans through, and writes adjacent text nodes as one run (#2008, #2022, #2032).
- A reference label holds an opening `[` as content, a `%%` comment inside a bare emphasis run consumes the rest of the line, and a caption's number placeholder is the first `#` that does not begin a tag (#1827).
- A nested item's bare `:::` run opens its div in that item, a code span on an indented continuation line begins at its backtick run, and an unclosed inline HTML opener is bounded at the end of its block, so the later blocks survive (#1827).
- A list keeps its tightness on the Markdown target, and the tight-item separator rule reaches an ATX heading, a fenced code block and a GFM table as well as the two spellings already named (#1900, #1911, #1912, #1914).
- A tight item's sibling quotes and tables are kept apart, since a quote absorbs a following quote or table rather than being interrupted by it (#1924, #1925).
- A task item's continuation lines are padded to the item's content column rather than past its checkbox, so a heading, fence, table or nested list below the first paragraph reaches the output (#1929, #1934, #1938).
- An emphasis that follows an escaped marker keeps its `**` or `*` spelling on the Markdown target, and frontmatter is kept (#1831, #1836).
- A link whose fragment names no heading survives with the ordinary destination encoding, so `[CHAPTER III.](#chap03)` no longer collapses to its label (#2001, #2014).
- A hard break inside a table cell is written as `<br>` on the Markdown target, in an inline cell and in a block-bearing one, rather than flattened to a space; the plain, ANSI and canonical Carve targets still flatten it (#2043, #2052, #2114, markup-carve/carve#2362).
- A tight item's separator is dropped before a div opening with a list (#2133).
- The Markdown importer keeps an ordered task item's marker as the text it was written as, and reads a box for a bullet task item whose label is also defined (#1886, #1888, #1890, #1891, #1899).
- The Markdown importer reads a task box only where the cmark-gfm tasklist extension reaches it, and reports an ordered task item's lost checkbox as `structure-unspellable` in one wording at both the Markdown and the HTML entry point (#1902, #1904, #1920, #1928, #1948).
- Markdown import keeps decoded line endings inside inline text, embedded backticks in raw inline HTML, empty headings as raw HTML blocks, and URL encoding and email destinations (#2098, #2110, #2112, #2126, #2134).
- Markdown import keeps div-wrapped paragraphs after nested lists, and unwraps same-kind nesting only where it should be unwrapped (#2135, #2136, #2137).
- A code block whose language hint is unsupported is kept with the hint omitted whole, rather than shortened to a different language or written as an invalid fence (#2139, #2140, #2145, #2151, markup-carve/carve#2522).
- Djot import preserves block, span and word attributes and folds heading continuation lines (#2131, #2132, #2149).
- Multiline elements and code inside an imported table cell stay on one Carve row, with the loss reported where content must be flattened (#1910, #1931).
- An unsupported block element is replaced by its children in place, so the headings, lists and code blocks inside a custom or unknown tag survive with only the wrapper reporting `element-unwrapped` (#1990).
- A list with no `<li>` is dropped with one `element-dropped` row at `warning` covering its attributes, while stray children move ahead of where the list stood (#1993, markup-carve/carve#2367).
- A container title the quoted slot cannot spell becomes the body's first paragraph reported as `structure-unspellable`, so an import that used to fail the whole document with `SourceUnspellable` completes (#2004).
- HTML import reads a `<math>` with no TeX as its text where its tokens read in order, rather than dropping the formula, and keeps one space where an `mspace` separates two letters or digits (#1999, #2000).
- A formula whose MathML the page hides imports once, through its fallback image's `alt`; a fraction or a script still drops (markup-carve/carve#2361).
- HTML import keeps a table cell's alignment in every mode, drops a multi-line comment in a cell with its row, and lets a raw block in a cell contribute nothing (#2007, #2011, #2012, #2013, #2015, #2017, #2019).
- HTML import trims edge whitespace on cells and terms, moves nested formatting whitespace outside links and spans, and collapses plain-text layout whitespace at flattened block boundaries to one space, nested lists in table cells included (#2020, #2021, #2027, #2028, #2030, #2033, #2035).
- Imported key-values keep document order, a URL-list attribute is carried instead of refused, an attribute-less definition list merges into the one before it, and a figure and its target are written in one attribute line (#2036, #2039, #2040, #2042, #2045, #2046, #2087).
- `LinkPolicy` reads the host a browser reads, and a denied-scheme destination is imported as its content (#1870, #1872, markup-carve/carve#2255).
- A raw-kept element reports its refused attributes, and a `style` in kept bytes is read through the refusal policy, so the row carries the code, severity and owner every other refused attribute gets (#1873, #1882, #1889).
- A `style` declaration's `url(...)` arguments are read off the same comment-stripped, escape-decoded text the renderer acts on, so the report cannot describe a danger the renderer does not leave behind (#1892, #1913).
- An unspellable attribute name is reported in the ruled words (#1921, #1943).
- A directive's quoted title survives parse, wire, writer and render, is walked where an admonition's is walked, and is visited at the eleven further traversals that skipped it (#1874, #1879, #1880, #1885, #1895, #1908).
- The directive-as-admonition substitution is reported as a degradation, and an active index directive writes its title and its label before its authored body and generated list (#1909, #1919, #1941, #1985).
- A placed element writes its opener and its closer at one column, so a glossary, an index, a `nav` and a block authored inside a toc marker stop paying the carrier's first-line pad twice (#1894, #1897, #1906).
- A placed reference list indents its items and closing tag to their container's depth (#1915).
- A placement a container cannot carry out is refused, rather than splicing an endnotes section into a block quote (#1922, #1927).
- A bare placement carrier survives a profile that denies nothing it uses, and a title or a `[label]` keeps a body-less container through the profile filter, as a caption keeps a figure group (#1936, #1942, #1974).
- `carve lint` gains reference and footnote diagnostics and completes its default triggers (#1935, #1939, #2072).
- `carve lint` reports `references-placement-in-container` for a nested references marker when citations are enabled, and lines its habit checks up with the parser's diagnostic boundaries (#2077, #2138).
- The ProseMirror bridge carries a container title's inline words through its flatten, and writes a degraded composite figure's group caption as a trailing paragraph inside the `carveDiv` that `from_prosemirror` accepts (#1785, #1944, #1947).
- The ProseMirror bridge reads `tag` through its own schema map entry rather than as a position inside `mention`, and keeps the link or span wrapping an image carrying marks instead of returning a bare block image (#1986, #2175, markup-carve/carve#2586).
- The BBCode importer spells the four formatting tags the way the Carve writer would, and escapes the inline constructs a post's own text forms beside the tags it converted (#1813, #1825, #1842).
- The BBCode importer keeps an empty quote as a `>` block instead of dropping it, with no trailing space on a blank line inside a quote (#1843, #1952).
- The autolink extension decodes backslash escapes in a bare URL (#1954).
- Verse and line-block text keeps its columns: indentation inside list items, a whitespace-only verbatim line stripped at its fence opener's column, and a generated verse column left unplaced (#1992, #2059, #2061).
- Hyphen-only verse text survives the formatter, and text beside an expanded tab carries positions mapped back to the source, with a leading tab staying inside the stanza paragraph's extent (#2062, #2103, #2107).
- Footnote continuations are collected inside quote prefixes, an item keeps its text when it opens with a note reference, and a figure target's positions are rebased inside an include (#2094, #2097, #2105, #2108).
- The plain-text escaper freezes a hash after an ampersand, so numeric-reference text cannot become a Carve tag (#1841).
- Imported source is a `fmt` fixed point for four more shapes, and code-span values and table-cell spacing are preserved (#2024, #2025, #2070).
- Retained marker and semantic attribute reports carry the severity and subject every other report gets, and migration reports verify the literal text they name (#2082, #2091).
- An extension container places its own output where the element can hold it: a list-table's grouping label precedes the table rather than sitting inside it, a code group's inner lines are written at column 0, and a nested code-group or tabs wrapper opens and closes at one column (#2200, #2202, #2207, markup-carve/carve#2632).
- A fenced quote keeps its closer when it is a figure target (#2201).
- The HTML importer escapes the opening bracket of a pair that crosses a formatting boundary, and decides that escape on the completed run, so its output re-reads as the document it was given and formatting it twice is stable (#2206, #2211, #2216, markup-carve/carve#2577).
- A critic mark does not pair across a bracket-run boundary (#2218).

### Improvements

- HTML list rendering appends nested blocks directly to the output instead of copying each child buffer through its ancestors. Nested list parsing also reuses the innermost marker content across its ownership checks.

- `to_ast_envelope_json` and `from_ast_envelope_json` read and write the versioned AST interchange envelope (#1963).
- `AstEnvelopeError` separates a newer contract, an unimplemented required extension and a foreign vocabulary from a tree that would not decode; a major too large for a machine integer is a version refusal too (#1966).
- A spanning table cell publishes its resolved extent, and a rowspan crossing a row-group boundary renders in one body group (#1850, #1854, markup-carve/carve#2224).
- JSON AST interchange carries ruby base and annotation pairs through rendering, profiles and canonical source output, with the flattened form reported as `ruby-flattened` and accepted by `--allow-loss ruby-flattened` (#1859, #1864).
- Line blocks keep their optional line-end ranges through JSON AST interchange, and a small-caps span is carried through every target (#1868).
- `block_extension` takes its specified wire name, and `block_extension`, `directive` and `ruby` join the canonical type vocabulary, so `is_type_allowed` stops answering "allowed" for a name it does not know (#1856, #1867).
- Conversion diagnostics name the AST structures and fields Carve source cannot preserve, and sections and block content reach a table cell through AST JSON, rendering, extensions and the ProseMirror bridge (#1893).
- Validated node identity, annotation range and provenance sidecars keep the ids of unchanged nodes across incremental snapshots, and the ProseMirror bridge builds the four types carve-grammars named for it (#1976).
- `ast::dispose_blocks` and `ast::dispose_inlines` drop a detached block or inline tree with the same iterative teardown `Document` uses, and `Document` gains depth-checked cloning and equality (#1917, #1918, #1926).
- Ordinary `drop` on detached nodes, and the derived `Clone`, `Debug` and equality traits, remain recursive (#2102).
- A spoiler wrapper follows the pinned extension attribute-order rule with and without an authored class slot, and annotation offsets use a fixed codepoint projection independent of JSON key order, including image alt text, math, breaks and generated spaces (#1981).
- Table heads and feet keep their attributes through AST exchange and HTML import: HTML applies them to `thead`, `tbody` and `tfoot`, and the source and text targets report the ones they discard (#1989, markup-carve/carve#2339).
- The canonical writer's escape search answers a probe whose bytes it has already judged by comparing them rather than reparsing, leaving the decisions, the budget spent and the output unchanged; about 40% of the probes on an imported web page take that path (#1991, #1995).
- The escape search finishes wherever the probes are cheap and bounds the extended search, so canonical output reaches the minimal form on more documents without the search running away, and a bare empty paragraph no longer reaches the tree (#2050, #2051).
- `carve migrate --from html` converts a page dense with brackets faster, since the two newly named occurrences are escaped without a search (markup-carve/carve#2357).
- `carve migrate --from html` streams accepted HTML instead of buffering the whole output, and incremental reparsing reuses plain paragraphs that did not move (#2090, #2093).
- List-table import is available as an option, and a list table is written as a pipe table on the Markdown target (#2031).
- An inline comment keeps its fenced spelling on the AST JSON wire (#2063).
- `Document::summary()` provides fixed-size metadata for logging without traversing or exposing AST content (#2048).
- AST JSON errors expose their kind, unknown-field path, and syntax location while preserving their display messages and serde error causes (#2044).
- HTML import recognizes explicit code-language hints on code blocks and Sphinx, GitHub and MediaWiki wrappers, with validated tokens and deterministic fallback (#2023, markup-carve/carve#2387).
- Nested lists scan less and HTML import copies fewer buffers (#2219).

## [0.1.6] - 2026-09-18

### Added

- The CLI accepts repeatable `--extension` registry keys, tabs and citation
  modes, section-wrapper opt-out, and source-line annotations
  (markup-carve/carve-rs#1755).
- `Options` accepts authoritative mention and tag resolver callbacks with node
  attributes and opaque host context (markup-carve/carve-rs#1682).
- `IncludeResolver` gains a defaulted `unresolved_id`, and `FileSystemResolver`
  answers it with where a missing target would be, so a host watches the file the
  author meant rather than the directive's spelling (markup-carve/carve-rs#1688).
- `carve --json` publishes the include dependency list, so a host can watch every
  file a document reads (markup-carve/carve-rs#1678).
- The extension registry publishes each fenced-render preset's static-renderer
  key, so a binding can list the diagram classes it will be asked for
  (markup-carve/carve-rs#1679).
- `from_prosemirror_with_report` returns the document with `dropped` and
  `degraded` maps, for what the editor payload lost on the way back
  (markup-carve/carve-rs#1759).

### Changed

- The ProseMirror bridge carries block source positions through `carvePos`, so
  collected link and footnote definitions retain their authored order and
  placement (markup-carve/carve-rs#1694).
- A mention or tag template that produces a denied URL now renders the inert
  span instead of an anchor with an empty `href` (markup-carve/carve-rs#1682).
- The Carve writer keeps the native `|=` header form for a table whose header
  spans trail its real header cells (`|= A |= B | < |`), instead of a GFM
  delimiter row. A leading span, a real cell after a header span, or a trailing
  rowspan still uses the delimiter row. The HTML importer, which renders through
  the writer, produces the native form too (markup-carve/carve-rs#1658).
- **Breaking:** Migration reports advance to schema version 2: `Carried` is renamed to
  `Preserved`, `Normalized` distinguishes semantics-preserving rewrites, and
  Markdown, Djot, and BBCode now emit a conservative `Dropped`/`Fallback`
  finding because those paths do not yet expose construct-level fidelity.
  `MigrationReport` also gains `mode` and `adapter`. `ElementUnwrapped` moves
  from carried to degraded, opaque `raw-preserved` HTML moves to degraded,
  truncated diagnostics become dropped/fallback, and HTML `--check-loss` now
  passes preserved/normalized findings and fails degraded/dropped ones. The CLI
  emits the same report for every importer (markup-carve/carve-rs#1584).

- Add processor-level file inclusion (`{{ path }}`, PART 9 §19 rules I1-I11):
  `expand_includes` expands directives with a host-supplied `IncludeResolver`,
  with section and line-range selection, heading-level shifts, cross-file id and
  footnote-label renaming, cycle, depth and byte budgets, and dependency
  reporting. The core parser opens no file: with no resolver the directive stays
  literal. `FileSystemResolver` sits behind the default-on `fs` feature, so a
  build with that feature off carries no file-opening code. The CLI gains
  `--include-root` and `carve flatten`, which writes the document back with
  every include expanded (markup-carve/carve-rs#241).
- **Breaking:** `IncludeResolver::resolve` returns
  `Result<IncludeResolved, IncludeDenial>` instead of `Option<IncludeResolved>`,
  so a refusal says which class it is and `IncludeDependency` carries it. To
  migrate, map `None` to `Err(IncludeDenial::NotFound)` or
  `Err(IncludeDenial::Unresolved)`, which is what every refusal meant before,
  and `Some(x)` to `Ok(x)`; a hand-built `IncludeDependency` adds
  `denial: None` (markup-carve/carve-rs#1648).
- **Breaking:** the `substitution` node carries its halves as `old` and `new`,
  two arrays of inline nodes, in place of the `oldText` and `newText` strings;
  `CriticSubstitute` changes the same way. An empty half is an empty array, and
  ingest refuses the old fields. Resolution and positions now reach both halves
  (markup-carve/carve-rs#1752, markup-carve/carve#2095).

### Fixed

- The ProseMirror bridge names a stock Tiptap mention by its `id`, falling back
  to `label` when `id` is missing or `null`, and never writes
  `mentionSuggestionChar`. A different `label` is reported as degraded, and a
  name with no Carve spelling, such as `Lea Thompson`, is written as the escaped
  text the editor showed and reported as degraded, since the name survives as
  that text (markup-carve/carve-rs#1759, markup-carve/carve-rs#1770).
- `render_carve` returns `SourceUnspellable` for a mention or tag whose name the
  grammar rejects, such as one with a space, an apostrophe, an outer or doubled
  dot, or a non-ASCII letter. It used to delete those characters and write a
  different name (markup-carve/carve-rs#1762).
- The ProseMirror bridge drops a mention's or tag's own attribute, such as
  `data-team`, and reports it under `dropped`, instead of losing it with an
  empty report or handing the writer a tree it refuses. On a mention written as
  text the attribute is reported as dropped, since nothing carries it.
  `render_carve` still refuses such a tree built by an API caller
  (markup-carve/carve-rs#1763, markup-carve/carve-rs#1770,
  markup-carve/carve-php#2167).
- The ProseMirror bridge drops a mention or tag that carries neither an `id` nor
  a `label` and reports it under `dropped`, keyed on the node kind, no field
  having held a name. It used to write a bare `@` or `#`, a character the
  payload never carried. `render_carve` still refuses such a tree built by an
  API caller (markup-carve/carve-rs#1773, markup-carve/carve-php#2176).
- An opener of an emphasis kind already open is content, bare or forced, and a
  braced inline of another kind starts its own scope for that rule and for the
  closer search (markup-carve/carve-rs#1741, markup-carve/carve-rs#1747).
- A substitution splits only at a `~>` outside code, math, an inline literal, a
  comment or an escape, and each half is inline content
  (markup-carve/carve-rs#1742).
- A code span's closer is searched for across the rest of the block, so a
  forced or editorial closer inside the span is code
  (markup-carve/carve-rs#1740).
- An unclosed code span ended at a forced or editorial closer drops the line
  break before it, except in a line block (markup-carve/carve-rs#1748).
- `render_carve` writes an empty delimited comment between two touching
  backtick runs, such as two adjacent code spans, which it used to merge into
  one span (markup-carve/carve-rs#1743).
- `render_carve` returns `SourceUnspellable` for a table row whose every cell is
  blank, and the HTML importer drops such a row with a `structure-unspellable`
  diagnostic, keeping the rest of the table (markup-carve/carve-rs#1735).
- The HTML and Markdown importers keep the title of a link or image that names
  no destination, on the span that replaces it (markup-carve/carve-rs#1738).
- The ProseMirror bridge reports a substitution whose halves hold more than
  text, and an emphasis inside one of its own kind, as degraded instead of
  returning a different tree (markup-carve/carve-rs#1752,
  markup-carve/carve-rs#1747).
- `render_carve` returns `SourceUnspellable` for a mention or a tag that carries
  attributes, where it used to drop them (markup-carve/carve-rs#1737).
- A link, image or span after a backtick an earlier construct used up is read,
  where the paragraph's later brackets used to stay literal
  (markup-carve/carve-rs#1733).
- The HTML importer drops an inline element the HTML left empty, such as
  `<strong></strong>`, which it wrote as delimiters that read back as text
  (markup-carve/carve-rs#1719).
- `render_carve` returns `SourceUnspellable` for an emphasis, insertion or
  deletion inside one of its own kind in the same scope, and the HTML importer
  unwraps the inner one with a `structure-unspellable` diagnostic
  (markup-carve/carve-rs#1725, markup-carve/carve-rs#1741).
- `render_carve` returns `SourceUnspellable` for a mention or tag directly
  against a word character (markup-carve/carve-rs#1729).
- `render_carve` writes a hard break in a table cell as one space, which kept
  the row from ending; the HTML importer reports it as `structure-unspellable`
  (markup-carve/carve-rs#1714).
- `render_carve` escapes the colon of a trailing `:name` before a link, span,
  note reference or citation, which read back as an inline extension
  (markup-carve/carve-rs#1726).
- The Markdown importer writes a link with an empty destination as its text and
  such an image as its alt text (markup-carve/carve-rs#1717).
- `render_carve` returns `SourceUnspellable` for an empty code span its backtick
  run cannot end, and the HTML importer drops such a span with a
  `structure-unspellable` diagnostic (markup-carve/carve-rs#1705).
- The HTML importer also drops an emphasis, insertion or deletion that held only
  such a span, which it wrote as bare delimiters (markup-carve/carve-rs#1718).
- `render_carve` escapes a caret that ends a text node before a link, span, note
  reference or citation, which read back as an inline note
  (markup-carve/carve-rs#1710).
- The HTML importer drops the space after a `<br>`, so its output is a fixed
  point of `carve fmt` (markup-carve/carve-rs#1706).
- An emphasis ending in a hard break keeps its closer in the Carve writer and the
  HTML importer (markup-carve/carve-rs#1702).
- An include directive closes at the first `}}` outside a quoted run, so a quoted
  value may carry the pair (markup-carve/carve-rs#1614).
- A relative include root is refused rather than resolved against the process
  working directory, and the byte budget charges a target that breaks it and
  publishes the total read (markup-carve/carve-rs#1612, markup-carve/carve-rs#1617).
- The Carve writer keeps a block image, a merged run and a line comment in the
  tight item that hosts them instead of letting a re-parse pull them into a
  sub-list (markup-carve/carve-rs#1602, markup-carve/carve-rs#1596).
- An admonition title, a definition term, a figure caption and a container label
  move emphasis padding outside the delimiters in Markdown too
  (markup-carve/carve-rs#1616).
- `render_carve` writes a frontmatter block as the author wrote it. It rebuilt the
  block from the parsed key/value map, which dropped a JSON or TOML block and
  key-sorted a YAML one behind a bare `---` (markup-carve/carve-rs#1695).
- Writing a paragraph that holds many include directives no longer costs the
  square of its length (markup-carve/carve-rs#1698).
- The Markdown writer no longer escapes a hash right after a task box, which no
  reader takes for a heading (markup-carve/carve-rs#1691).
- A comment whose content opens with `%` is written back with its full opener run
  instead of a shorter marker and a stray character (markup-carve/carve-rs#1591).
- A raw-HTML profile error points the author at Carve markup, not Djot
  (markup-carve/carve-rs#1637).
- A footnote written into a description body gets the same per-marker body floor
  as a nested note: an opener or plain continuation at that floor belongs to the
  note, a column-0 tail is top-level, and a list in the body starts at its marker
  (markup-carve/carve-rs#1577, markup-carve/carve-rs#1580,
  markup-carve/carve-rs#1583).
- The Markdown writer escapes a hash where the emitted line would read it as a
  heading: one opening a line inside a paragraph, and a heading's own trailing
  run, which a CommonMark reader takes for the closing sequence and drops
  (markup-carve/carve-rs#1681, markup-carve/carve-rs#1687).
- Markdown emphasis survives seams it used to lose: two adjacent delimiter runs
  stay apart, an escaped marker no longer lengthens the run beside it, a run
  that cannot flank falls back to inline HTML, and a literal tilde is escaped
  because GFM reads it as a delimiter (markup-carve/carve-rs#1624,
  markup-carve/carve-rs#1677, markup-carve/carve-rs#1620,
  markup-carve/carve-rs#1641).
- A bare emphasis closer no longer reaches inside a braced inline, a link
  destination or an autolink, and the fast layout path answers as the parser
  does (markup-carve/carve-rs#1638, markup-carve/carve-rs#1665,
  markup-carve/carve-rs#1671).
- The Carve writer braces an emphasis a re-parse would read differently: one
  whose bare opener the writer had just refused, and an italic whose content
  opens and closes with a strong marker (markup-carve/carve-rs#1656,
  markup-carve/carve-rs#1673).
- An underscore pair in text is escaped where the emitted BLOCK would pair it
  rather than the line alone, and a same-strength nesting stays readable
  (markup-carve/carve-rs#1653, markup-carve/carve-rs#1659,
  markup-carve/carve-rs#1642).
- A forced-span closer strips the unclosed verbatim run it ends, so a span
  holding one space renders an empty code element as the other engines do
  (markup-carve/carve-rs#1684).
- An inline include leaves ONE text run, spanned in the host file, instead of
  the adjacent text nodes PART 12 §1a forbids, and an included child is parsed
  with the caller's extensions (markup-carve/carve-rs#1683,
  markup-carve/carve-rs#1651).
- The ProseMirror bridge reports the mark run two adjacent spans come back as,
  and keeps two links with different destinations apart instead of merging them
  and losing the second (markup-carve/carve-rs#1667,
  markup-carve/carve-rs#1675).
- An empty code span survives a ProseMirror round trip. A mark cannot span zero
  characters, so the span used to leave the document with both loss maps empty
  (markup-carve/carve-rs#1689).
- Markdown and Djot import keep what they used to drop: inline HTML, attributed
  and unpaired raw HTML, structural Djot constructs, and fidelity and confidence
  on every diagnostic (markup-carve/carve-rs#1594, markup-carve/carve-rs#1603,
  markup-carve/carve-rs#1582, markup-carve/carve-rs#1588).
- The Markdown renderer moves emphasis padding outside the delimiters, so content that begins or ends with whitespace still reads as emphasis rather than literal text; content that is only whitespace falls back to inline HTML (markup-carve/carve-rs#1599, markup-carve/carve-js#1683).
- A nested note ends at a definition below its own body floor, so a trailing
  line further down belongs to the surviving ancestor rather than reaching a
  floor that has already closed (markup-carve/carve-rs#1575, markup-carve/carve#1971,
  markup-carve/carve#1918).
- A trailing line after a consumed definition in a stack of nested notes is
  placed by column-reach. A note nested one column shy of its host's body column
  keeps a residual marker indent, so a line below the inner note's own content
  column falls to the reachable ancestor note instead of the innermost one,
  matching carve-js (markup-carve/carve-rs#1573, markup-carve/carve#1946,
  markup-carve/carve-php#1895).
- A description item following a nested closed fence opens a new item instead of
  being absorbed into the one above, matching the other engines
  (markup-carve/carve-rs#1572, markup-carve/carve#1970). `carve fmt` no longer inserts a separating blank
  before that item, converging its `carve` output with carve-js and carve-php.

[0.1.10]: https://github.com/markup-carve/carve-rs/compare/0.1.9...0.1.10
[0.1.9]: https://github.com/markup-carve/carve-rs/compare/0.1.8...0.1.9
[0.1.8]: https://github.com/markup-carve/carve-rs/compare/0.1.7...0.1.8
[0.1.7]: https://github.com/markup-carve/carve-rs/compare/0.1.6...0.1.7
[0.1.6]: https://github.com/markup-carve/carve-rs/compare/0.1.5...0.1.6
