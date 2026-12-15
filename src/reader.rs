use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use polars_core::functions::concat_df_diagonal;
use polars_core::prelude::*;
use polars_io::prelude::*;

/// Expand a file path or glob pattern into matching regular file paths.
fn expand_glob(pattern: &str) -> PolarsResult<Vec<PathBuf>> {
    let direct = Path::new(pattern);
    if direct.is_file() {
        return Ok(vec![direct.to_path_buf()]);
    }

    let entries = glob::glob(pattern)
        .map_err(|e| PolarsError::ComputeError(format!("Invalid glob '{}': {}", pattern, e).into()))?;

    let mut paths = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| {
            PolarsError::ComputeError(format!("Glob error for '{}': {}", pattern, e).into())
        })?;
        if path.is_file() {
            paths.push(path);
        }
    }

    if paths.is_empty() {
        return Err(PolarsError::ComputeError(
            format!("No files matched: {}", pattern).into(),
        ));
    }
    Ok(paths)
}

fn read_with(
    pattern: &str,
    mut read_one: impl FnMut(File) -> PolarsResult<DataFrame>,
) -> PolarsResult<DataFrame> {
    let paths = expand_glob(pattern)?;
    let mut dfs = Vec::with_capacity(paths.len());

    for path in paths {
        let file = File::open(&path).map_err(|e| {
            PolarsError::ComputeError(format!("Cannot open '{}': {}", path.display(), e).into())
        })?;
        dfs.push(read_one(file)?);
    }

    if dfs.len() == 1 {
        return Ok(dfs.pop().unwrap());
    }

    concat_df_diagonal(&dfs)
}

/// Read Arrow IPC files matching `pattern`.
pub fn read_ipc(pattern: &str) -> PolarsResult<DataFrame> {
    read_with(pattern, |file| IpcReader::new(file).finish())
}

/// Read Arrow IPC Stream files matching `pattern`.
pub fn read_ipc_stream(pattern: &str) -> PolarsResult<DataFrame> {
    read_with(pattern, |file| IpcStreamReader::new(BufReader::new(file)).finish())
}

/// Read Parquet files matching `pattern`.
pub fn read_parquet(pattern: &str) -> PolarsResult<DataFrame> {
    read_with(pattern, |file| ParquetReader::new(file).finish())
}
