mod cli;
mod display;
mod reader;

use clap::Parser;
use cli::Cli;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let (term_width, max_cols) = display::init_display(cli.max_rows);
    let preview = reader::read(&cli.command, cli.max_rows, max_cols)?;

    if preview.total_rows == 0 {
        println!("Warning: DataFrame is empty (0 rows)");
    } else {
        display::display_df(&preview, term_width, max_cols);
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}
