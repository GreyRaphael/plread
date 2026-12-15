use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use polars_core::df;
use polars_core::prelude::*;
use polars_io::prelude::*;

static TEMP_DIR_SEQ: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "plread_{}_{}_{}",
            prefix,
            std::process::id(),
            seq
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plread_exe() -> Command {
    Command::new(env!("CARGO_BIN_EXE_plread"))
}

fn write_parquet(path: &Path, df: &mut DataFrame) {
    let mut file = File::create(path).unwrap();
    ParquetWriter::new(&mut file).finish(df).unwrap();
}

fn write_ipc(path: &Path, df: &mut DataFrame) {
    let mut file = File::create(path).unwrap();
    IpcWriter::new(&mut file).finish(df).unwrap();
}

fn write_ipc_stream(path: &Path, df: &mut DataFrame) {
    let mut file = File::create(path).unwrap();
    IpcStreamWriter::new(&mut file).finish(df).unwrap();
}

#[test]
fn test_help() {
    let output = plread_exe().args(["--help"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("plread"));
    assert!(stdout.contains("ipc"));
    assert!(stdout.contains("parquet"));
}

#[test]
fn test_ipc_subcommand_help() {
    let output = plread_exe().args(["ipc", "--help"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("--max-rows"));
}

#[test]
fn test_no_match_returns_error() {
    let output = plread_exe()
        .args(["ipc", "nonexistent_dir/*.ipc"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Error"));
}

#[test]
fn test_read_parquet_with_max_rows_and_dtypes() {
    let dir = TempDir::new("parquet_max_rows");
    let file_path = dir.path().join("sample.parquet");

    let ids: Vec<i64> = (0..20).collect();
    let small: Vec<i8> = (0..20).collect();
    let labels: Vec<String> = (0..20).map(|i| format!("row_{i}")).collect();
    let scores: Vec<f64> = (0..20).map(|i| i as f64 * 1.5).collect();

    let mut df = df!(
        "id" => ids,
        "small" => small,
        "label" => labels,
        "score" => scores,
    )
    .unwrap();
    write_parquet(&file_path, &mut df);

    let output = plread_exe()
        .args(["parquet", file_path.to_str().unwrap(), "--max-rows", "4"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 20 rows x 4 columns"), "{stdout}");
    assert!(stdout.contains("…"), "{stdout}");
    assert!(stdout.contains("row_0"), "{stdout}");
    assert!(stdout.contains("row_19"), "{stdout}");
    assert!(!stdout.contains("row_10"), "{stdout}");
}

#[test]
fn test_read_ipc_glob_diagonal_concat() {
    let dir = TempDir::new("ipc_glob");

    let mut df_a = df!(
        "id" => [1i64, 2],
        "x" => [10i64, 20],
    )
    .unwrap();
    let mut df_b = df!(
        "id" => [3i64, 4],
        "y" => ["foo", "bar"],
    )
    .unwrap();

    write_ipc(&dir.path().join("a.ipc"), &mut df_a);
    write_ipc(&dir.path().join("b.ipc"), &mut df_b);

    let pattern = format!("{}/*.ipc", dir.path().display());
    let output = plread_exe().args(["ipc", &pattern]).output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 4 rows x 3 columns"), "{stdout}");
    assert!(stdout.contains("id"), "{stdout}");
    assert!(stdout.contains("x"), "{stdout}");
    assert!(stdout.contains("y"), "{stdout}");
    assert!(stdout.contains("null"), "{stdout}");
    assert!(stdout.contains("foo"), "{stdout}");
}

#[test]
fn test_read_ipc_stream_multiple_args() {
    let dir = TempDir::new("ipc_stream_multi");
    let f1 = dir.path().join("part1.arrow");
    let f2 = dir.path().join("part2.arrow");

    let d1 = Series::new("dt".into(), &[19723i32, 19724]).into_date();
    let mut df1 = DataFrame::new_infer_height(vec![
        Column::new("id".into(), &[1i64, 2]),
        d1.into_column(),
    ])
    .unwrap();

    let d2 = Series::new("dt".into(), &[19725i32, 19726]).into_date();
    let mut df2 = DataFrame::new_infer_height(vec![
        Column::new("id".into(), &[3i64, 4]),
        d2.into_column(),
    ])
    .unwrap();

    write_ipc_stream(&f1, &mut df1);
    write_ipc_stream(&f2, &mut df2);

    let output = plread_exe()
        .args([
            "ipc-stream",
            f1.to_str().unwrap(),
            f2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 4 rows x 2 columns"), "{stdout}");
    assert!(stdout.contains("2024-01-01"), "{stdout}");
    assert!(stdout.contains("2024-01-04"), "{stdout}");
}

#[test]
fn test_empty_dataframe_prints_warning() {
    let dir = TempDir::new("empty_parquet");
    let file_path = dir.path().join("empty.parquet");

    let mut df = df!(
        "a" => Vec::<i64>::new(),
        "b" => Vec::<String>::new(),
    )
    .unwrap();
    write_parquet(&file_path, &mut df);

    let output = plread_exe()
        .args(["parquet", file_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Warning: DataFrame is empty (0 rows)"), "{stdout}");
}

#[test]
fn test_glob_skips_subdirectories() {
    let dir = TempDir::new("skip_dirs");
    fs::create_dir(dir.path().join("sub")).unwrap();

    let mut df = df!(
        "k" => [1i64, 2],
        "v" => ["a", "b"],
    )
    .unwrap();
    write_parquet(&dir.path().join("data.parquet"), &mut df);

    let pattern = format!("{}/*", dir.path().display());
    let output = plread_exe().args(["parquet", &pattern]).output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 2 rows x 2 columns"), "{stdout}");
}
