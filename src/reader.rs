use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use polars_core::functions::concat_df_diagonal;
use polars_core::prelude::*;
use polars_io::prelude::*;

use crate::cli::Format;

/// Expand file paths or glob patterns into matching regular file paths.
fn expand_globs(patterns: &[String]) -> PolarsResult<Vec<PathBuf>> {
    let mut paths = Vec::new();

    for pattern in patterns {
        let direct = Path::new(pattern);
        if direct.is_file() {
            paths.push(direct.to_path_buf());
            continue;
        }

        let entries = glob::glob(pattern).map_err(|e| {
            PolarsError::ComputeError(format!("Invalid glob '{}': {}", pattern, e).into())
        })?;

        let mut matched = false;
        for entry in entries {
            let path = entry.map_err(|e| {
                PolarsError::ComputeError(format!("Glob error for '{}': {}", pattern, e).into())
            })?;
            if path.is_file() {
                paths.push(path);
                matched = true;
            }
        }

        if !matched {
            return Err(PolarsError::ComputeError(
                format!("No files matched: {}", pattern).into(),
            ));
        }
    }

    Ok(paths)
}

/// Read Arrow IPC, IPC Stream, or Parquet files according to `format`.
pub fn read(format: &Format) -> PolarsResult<DataFrame> {
    let patterns = match format {
        Format::Ipc(args) | Format::IpcStream(args) | Format::Parquet(args) => &args.patterns,
    };

    let paths = expand_globs(patterns)?;
    let mut dfs = Vec::with_capacity(paths.len());

    for path in paths {
        let file = File::open(&path).map_err(|e| {
            PolarsError::ComputeError(format!("Cannot open '{}': {}", path.display(), e).into())
        })?;
        let df = match format {
            Format::Ipc(_) => IpcReader::new(file).set_rechunk(false).finish()?,
            Format::IpcStream(_) => IpcStreamReader::new(BufReader::new(file))
                .set_rechunk(false)
                .finish()?,
            Format::Parquet(_) => ParquetReader::new(file).finish()?,
        };
        dfs.push(df);
    }

    if dfs.len() == 1 {
        return Ok(dfs.pop().unwrap());
    }

    concat_df_diagonal(&dfs)
}
