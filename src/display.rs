use terminal_size::terminal_size;

use crate::reader::PreviewData;

/// Configure polars env vars before spawning any worker threads or printing a DataFrame.
/// Returns (terminal_width, max_cols) for display purposes.
pub fn init_display(max_rows: usize) -> (usize, usize) {
    let width = terminal_size().map(|(w, _)| w.0 as usize).unwrap_or(120);
    let max_cols = (width / 15).max(1);

    // SAFETY: called at CLI startup before any Polars/Rayon threads are spawned
    unsafe {
        std::env::set_var("POLARS_FMT_TABLE_HIDE_DATAFRAME_SHAPE_INFORMATION", "1");
        std::env::set_var("POLARS_FMT_MAX_ROWS", max_rows.to_string());
        std::env::set_var("POLARS_TABLE_WIDTH", width.to_string());
        std::env::set_var("POLARS_FMT_MAX_COLS", max_cols.to_string());
    }

    (width, max_cols)
}

pub fn display_df(preview: &PreviewData, term_width: usize, max_cols: usize) {
    println!(
        "Shape: {} rows x {} columns (terminal: {}w, dynamic display limit: {} cols)",
        preview.total_rows,
        preview.total_cols,
        term_width,
        max_cols
    );
    println!("{}", preview.df);
}
