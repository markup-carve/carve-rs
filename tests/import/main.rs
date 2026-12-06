// Integration tests grouped by area to share one Cargo test executable.
#[path = "../support/common.rs"]
mod common;
#[path = "../support/holds.rs"]
mod holds;
mod import_cases;
mod import_col_style_5574;
mod import_conformance_47;
mod import_display_math_line_break_7183;
mod import_emptied_body_attrs_6640;
mod import_empty_code;
mod import_empty_inline_6859;
mod import_empty_inline_lang_dir_6884;
mod import_empty_lang_7066;
mod import_empty_math_5099;
mod import_empty_notes_7092;
mod import_endnotes_without_list_7060;
mod import_figure_attribute_losses_7547;
mod import_heading_fragments_7024;
mod import_headless_align_6607;
mod import_hub_rs_pa;
mod import_label_7087;
mod import_link_title_section_6639;
mod import_math_line_edge_whitespace_7186;
mod import_note_order_7094;
mod import_options_labels_5059;
mod import_picture_image_run_6976;
mod import_ports_5016_5018;
mod import_reader_order_4898;
mod import_row_span_columns_6738;
mod import_rowspan_zero_7438;
mod import_section_carrier_loss_7550;
mod import_th_head_6623;
mod import_thead_td_6663;
mod import_unclosed_math_4734;
mod table_import_g1;
