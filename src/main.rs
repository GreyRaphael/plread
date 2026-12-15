mod cli;
mod display;
mod reader;

use clap::Parser;
use cli::{Cli, Format};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let max_rows = match &cli.command {
        Format::Ipc(args) | Format::IpcStream(args) | Format::Parquet(args) => args.max_rows,
    };
    let (term_width, max_cols) = display::init_display(max_rows);

    let df = match &cli.command {
        Format::Ipc(args) => reader::ipc::read_ipc(&args.pattern)?,
        Format::IpcStream(args) => reader::ipc_stream::read_ipc_stream(&args.pattern)?,
        Format::Parquet(args) => reader::parquet::read_parquet(&args.pattern)?,
    };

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
