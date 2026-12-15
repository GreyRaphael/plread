mod cli;
mod display;
mod reader;

use clap::Parser;
use cli::Cli;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let (term_width, max_cols) = display::init_display(cli.max_rows);
    let df = reader::read(&cli.command)?;

    if df.height() == 0 {
        println!("Warning: DataFrame is empty (0 rows)");
    } else {
        display::display_df(&df, term_width, max_cols);
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}
