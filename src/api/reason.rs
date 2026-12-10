//! The reason codes of the typed errors (`data/errors.json`, C2-T-080) and
//! the failure categories of C2-T-040. A later contract version may add a
//! code, so every enum here is `#[non_exhaustive]`: match it with a `_` arm.

macro_rules! codes {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $code:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $($(#[$vmeta])* $variant,)+
        }

        impl $name {
            /// The code as `data/errors.json` spells it.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $code,)+
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl PartialEq<str> for $name {
            fn eq(&self, other: &str) -> bool {
                self.as_str() == other
            }
        }

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.as_str() == *other
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }
    };
}

codes! {
    /// The failure category of the command line (C2-T-040, `data/cli.json`).
    ErrorCategory {
        /// `usage`.
        Usage => "usage",
        /// `input-invalid`.
        InputInvalid => "input-invalid",
        /// `input-unreadable`.
        InputUnreadable => "input-unreadable",
        /// `render-loss`.
        RenderLoss => "render-loss",
        /// `ast-json-invalid`.
        AstJsonInvalid => "ast-json-invalid",
        /// `writer-refused`.
        WriterRefused => "writer-refused",
        /// `import-input-invalid`.
        ImportInputInvalid => "import-input-invalid",
        /// `import-tree-invalid`.
        ImportTreeInvalid => "import-tree-invalid",
        /// `include-unresolved`.
        IncludeUnresolved => "include-unresolved",
        /// `flatten-changed`.
        FlattenChanged => "flatten-changed",
        /// `merge-conflict`.
        MergeConflict => "merge-conflict",
        /// `output-unwritable`.
        OutputUnwritable => "output-unwritable",
    }
}

impl ErrorCategory {
    /// The exit status of the category: 1 for a result the command refuses to
    /// write, 2 for input or usage it cannot read.
    #[must_use]
    pub const fn status(self) -> i32 {
        match self {
            Self::RenderLoss
            | Self::WriterRefused
            | Self::ImportTreeInvalid
            | Self::IncludeUnresolved
            | Self::FlattenChanged
            | Self::MergeConflict => 1,
            _ => 2,
        }
    }
}

codes! {
    /// Why a tree reader refused (`CarveTreeError`, C2-A-188).
    TreeErrorReason {
        /// The annotation-range sidecar or an annotation id (C2-A-214).
        InvalidAnnotations => "invalid-annotations",
        /// A field of the tree envelope (C2-A-013).
        InvalidEnvelope => "invalid-envelope",
        /// An extension declaration or extension node.
        InvalidExtension => "invalid-extension",
        /// Any other failure of the schema.
        InvalidValue => "invalid-value",
        /// A number that does not keep its value as binary64 (C2-A-219).
        JsonNumber => "json-number",
        /// Text that is no JSON value.
        JsonSyntax => "json-syntax",
        /// A node type that does not stand at its place.
        MisplacedNode => "misplaced-node",
        /// A root that is no document.
        NotATree => "not-a-tree",
        /// A reader check the schema does not express.
        ReaderCheck => "reader-check",
        /// Nesting past a reader bound.
        TooDeep => "too-deep",
        /// A field that is no field of its node.
        UnknownField => "unknown-field",
        /// A node type that no schema or declaration names.
        UnknownNodeType => "unknown-node-type",
        /// A required extension the reader does not know.
        UnknownRequiredExtension => "unknown-required-extension",
        /// An `astVersion` the reader does not read.
        UnsupportedVersion => "unsupported-version",
    }
}

codes! {
    /// Why a source-layout sidecar was refused (`CarveLayoutError`, C2-L-058).
    LayoutErrorReason {
        /// Entries out of document order, or two entries with one path.
        EntryOrder => "entry-order",
        /// A `source` that is no base64, or base64 of well-formed UTF-8.
        InvalidEncoding => "invalid-encoding",
        /// A range behind its end or past the source.
        InvalidRange => "invalid-range",
        /// A value of the wrong shape.
        InvalidRecord => "invalid-record",
        /// `wraps` out of order.
        InvalidWraps => "invalid-wraps",
        /// A sidecar that does not describe its source and tree.
        TreeMismatch => "tree-mismatch",
        /// `openerRaw` without `closerRaw`, or the other way round.
        UnpairedRaw => "unpaired-raw",
        /// A `version` other than the one of this contract.
        UnsupportedVersion => "unsupported-version",
    }
}

codes! {
    /// Why a merge could not complete (`CarveMergeError`, C2-T-063).
    MergeErrorReason {
        /// An internally inconsistent merge state.
        InconsistentState => "inconsistent-state",
    }
}

codes! {
    /// Why an option or argument was refused (`CarveOptionError`, C2-H-137).
    OptionErrorReason {
        /// A value the option does not take.
        InvalidValue => "invalid-value",
        /// A name that is no option.
        UnknownOption => "unknown-option",
        /// An option that no stage of the call reads.
        UnreadOption => "unread-option",
        /// An option this engine does not offer.
        UnsupportedOption => "unsupported-option",
    }
}

codes! {
    /// Why the `ProseMirror` bridge refused an editor document, mapping or render.
    ProseMirrorErrorReason {
        /// A document node or mark cannot be converted.
        InvalidDocument => "invalid-document",
        /// A mapping entry cannot be used.
        InvalidMapping => "invalid-mapping",
        /// A Carve tree could not be rendered as editor nodes.
        RenderRefused => "render-refused",
    }
}

codes! {
    /// Why a JSON Patch was refused (`CarvePatchError`, C2-T-045).
    PatchErrorReason {
        /// An operation that is no operation of RFC 6902, or a malformed pointer.
        InvalidOperation => "invalid-operation",
        /// A patch that is no list of operations.
        InvalidPatch => "invalid-patch",
        /// A `path` or `from` that names no member.
        MissingMember => "missing-member",
        /// A result that is no tree of contract 2.0.
        ResultInvalid => "result-invalid",
        /// A `fingerprint` that is not that of the tree.
        StaleTree => "stale-tree",
        /// A `test` operation that failed.
        TestFailed => "test-failed",
    }
}

codes! {
    /// Why a reversible patch was refused (`CarveReversiblePatchError`, C2-T-072).
    ReversiblePatchReason {
        /// A malformed patch field.
        InvalidPatch => "invalid-patch",
        /// An operation the replay refuses, or a replay result that is no tree.
        ReplayRefused => "replay-refused",
        /// A replay result whose fingerprint is not the stored endpoint.
        ResultFingerprintMismatch => "result-fingerprint-mismatch",
        /// An input tree that is not the stored start endpoint.
        StaleInput => "stale-input",
        /// A `version` other than 2.
        UnsupportedVersion => "unsupported-version",
    }
}

codes! {
    /// Why a source patch was refused (`CarveSourcePatchError`, C2-T-068).
    SourcePatchErrorReason {
        /// Two insertions at one offset.
        AmbiguousInsertion => "ambiguous-insertion",
        /// A fingerprint that is not `sha256:` and 64 lower-case hex digits.
        InvalidFingerprint => "invalid-fingerprint",
        /// A patch of the wrong shape.
        InvalidPatch => "invalid-patch",
        /// An edit boundary inside a code point.
        InvalidUtf8Boundary => "invalid-utf8-boundary",
        /// An edit past the source or with its end before its start.
        OutOfBounds => "out-of-bounds",
        /// Edits out of order or overlapping.
        OutOfOrderOrOverlap => "out-of-order-or-overlap",
        /// A source that is not the one the patch was made for.
        StaleSource => "stale-source",
        /// A `version` other than 2.
        UnsupportedVersion => "unsupported-version",
    }
}

codes! {
    /// Why an importer refused its input (`ImportInputError`, C2-M-006).
    ImportInputReason {
        /// Input past the length a reader accepts.
        InputTooLong => "input-too-long",
        /// Bytes that are not well-formed UTF-8.
        InvalidEncoding => "invalid-encoding",
        /// Input the reader cannot read.
        InvalidInput => "invalid-input",
        /// Input nested deeper than a reader accepts.
        TooDeep => "too-deep",
    }
}

codes! {
    /// The caller budget an `ImportLimitError` names (C2-M-114).
    ImportLimitOption {
        /// `maxNodes`.
        MaxNodes => "maxNodes",
        /// `maxDepth`, an option of carve-js and carve-rs beside C2-M-114.
        MaxDepth => "maxDepth",
    }
}
