#[path = "../support/cli_stdin.rs"]
mod cli_stdin;
// Integration tests grouped by area to share one Cargo test executable.
mod block_image_nested_image_6470;
mod block_image_note_alt;
mod caption_without_text_7502;
mod claimed_div_title_7558;
mod claimed_fence_caption_7584;
#[path = "../support/common.rs"]
mod common;
mod definition_followup_6507;
mod definition_tail_6507;
mod figure_group_panel_xref_4716;
mod figure_nesting_7300;
mod heading_numbers_duplicate_id_5194;
mod heading_reference_lookup_6852;
mod heading_shift;
#[path = "../support/holds.rs"]
mod holds;
mod layout_cell_wrap_text_4807;
mod layout_conformance;
mod layout_migrate;
mod layout_slice;
mod layout_span_cell_entry_4805;
mod layout_validation;
mod line_block_comment_blank_end_6631;
mod line_block_comment_block;
mod line_block_comment_opener;
mod list_loose_carrier_6844;
mod list_table_6835;
mod list_table_align_6858;
mod list_table_hint_6869;
mod list_table_import_6853;
mod list_table_markdown_5829;
mod list_table_markdown_7167;
mod marker_start_path_5131;
mod plus_continuation_7679;
mod plus_ends_body_8476;
mod plus_region_comments_8471;
mod plus_region_ownership_6131;
mod quote_caption_6161_6162;
mod table_formed_cell_header_5196;
mod table_group_comment_end_6706;
mod table_head_foot_6637;
mod table_kept_body_keys_6874;
mod table_rebuilt_key_order;
mod table_wrap_columns_6712;
mod table_wrap_header_mark_5185;
