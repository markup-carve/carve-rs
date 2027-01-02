// Integration tests grouped by area to share one Cargo test executable.
mod bbcode_import;
mod bbcode_restore_cases;
#[path = "../support/common.rs"]
mod common;
#[path = "../support/holds.rs"]
mod holds;
mod import_cases;
mod import_code_8333;
mod import_code_before_tag_8604;
mod import_code_continuations;
mod import_combining_mark_5842;
mod import_conformance_47;
mod import_display_math_line_break_7183;
mod import_djot_terminal_fence_8218;
mod import_empty_inline_lang_dir_6884;
mod import_empty_lang_7066;
mod import_empty_math_5099;
mod import_empty_notes_7092;
mod import_endnotes_without_list_7060;
mod import_figure_attribute_losses_7547;
mod import_heading_fragments_7024;
mod import_hub_rs_pa;
mod import_label_7087;
mod import_link_title_section_6639;
mod import_math_line_edge_whitespace_7186;
mod import_note_order_7094;
mod import_options_labels_5059;
mod import_ports_5016_5018;
mod import_reader_order_4898;
mod import_record_vocab;
mod import_reference_tag_label_6212;
mod import_section_carrier_loss_7550;
mod import_stanza_8338;
mod import_stanza_8341;
mod import_table_spans;
mod import_trial_scope_8369;
mod import_unclosed_math_4734;
mod import_whole_html_6365;
#[path = "../support/record.rs"]
mod record;
mod record_checks_6536;
mod table_import_g1;
#[path = "../support/written_source.rs"]
mod written_source;
