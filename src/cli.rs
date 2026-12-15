use clap::{Args, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "plread", version, about = "Preview Arrow IPC / IPC Stream / Parquet files")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Format,

    /// Maximum number of rows to display (head + tail combined)
    #[arg(long, default_value_t = 10, global = true)]
    pub max_rows: usize,
}

#[derive(Subcommand, Debug)]
pub enum Format {
    /// Read Arrow IPC files
    Ipc(InputArgs),
    /// Read Arrow IPC Stream files
    IpcStream(InputArgs),
    /// Read Parquet files
    Parquet(InputArgs),
}

#[derive(Args, Debug)]
pub struct InputArgs {
    /// File paths or glob patterns (e.g. "path/*.ipc" or path/*.ipc)
    #[arg(required = true)]
    pub patterns: Vec<String>,
}
