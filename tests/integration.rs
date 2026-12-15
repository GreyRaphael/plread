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

#[test]
fn test_parquet_wide_and_tall_preview() {
    let dir = TempDir::new("parquet_wide_tall");
    let file_path = dir.path().join("wide.parquet");

    let cols: Vec<Column> = (0..20)
        .map(|c| {
            let vals: Vec<String> = (0..30).map(|r| format!("c{c}_r{r}")).collect();
            Column::new(format!("c{c}").into(), vals)
        })
        .collect();
    let mut df = DataFrame::new_infer_height(cols).unwrap();
    write_parquet(&file_path, &mut df);

    let output = plread_exe()
        .args(["parquet", file_path.to_str().unwrap(), "--max-rows", "4"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 30 rows x 20 columns"), "{stdout}");
    assert!(stdout.contains("…"), "{stdout}");

    // First and last 4 columns (max_cols = 8 under 120w fallback)
    assert!(stdout.contains("c0_r0"), "{stdout}");
    assert!(stdout.contains("c3_r1"), "{stdout}");
    assert!(stdout.contains("c16_r28"), "{stdout}");
    assert!(stdout.contains("c19_r29"), "{stdout}");

    // Omitted middle rows and middle columns
    assert!(!stdout.contains("_r15"), "{stdout}");
    assert!(!stdout.contains("c10"), "{stdout}");
}

#[test]
fn test_parquet_multifile_slice_and_projection() {
    let dir = TempDir::new("parquet_multi_slice");
    let f1 = dir.path().join("part1.parquet");
    let f2 = dir.path().join("part2.parquet");
    let f3 = dir.path().join("part3.parquet");

    let mut df1 = df!(
        "col_a" => ["f1_r0", "f1_r1", "f1_r2", "f1_r3", "f1_r4"],
        "col_b" => [1i64, 2, 3, 4, 5],
        "col_c" => [10i64, 20, 30, 40, 50],
        "col_d" => [100i64, 200, 300, 400, 500],
        "col_e" => ["e0", "e1", "e2", "e3", "e4"],
    )
    .unwrap();
    let mut df2 = df!(
        "col_c" => [60i64, 70, 80, 90, 100],
    )
    .unwrap();
    let mut df3 = df!(
        "col_a" => ["f3_r0", "f3_r1", "f3_r2", "f3_r3", "f3_r4"],
        "col_b" => [11i64, 12, 13, 14, 15],
        "col_c" => [110i64, 120, 130, 140, 150],
        "col_d" => [1100i64, 1200, 1300, 1400, 1500],
        "col_e" => ["e10", "e11", "e12", "e13", "e14"],
        "col_f" => [1i64, 2, 3, 4, 5],
        "col_g" => [1i64, 2, 3, 4, 5],
        "col_h" => [1i64, 2, 3, 4, 5],
        "col_i" => [1i64, 2, 3, 4, 5],
        "col_z" => ["z_0", "z_1", "z_2", "z_3", "z_4"],
    )
    .unwrap();

    write_parquet(&f1, &mut df1);
    write_parquet(&f2, &mut df2);
    write_parquet(&f3, &mut df3);

    let output = plread_exe()
        .args([
            "parquet",
            f1.to_str().unwrap(),
            f2.to_str().unwrap(),
            f3.to_str().unwrap(),
            "--max-rows",
            "4",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 15 rows x 10 columns"), "{stdout}");
    assert!(stdout.contains("…"), "{stdout}");
    assert!(stdout.contains("f1_r0"), "{stdout}");
    assert!(stdout.contains("f1_r1"), "{stdout}");
    assert!(stdout.contains("null"), "{stdout}");
    assert!(stdout.contains("f3_r3"), "{stdout}");
    assert!(stdout.contains("f3_r4"), "{stdout}");
    assert!(stdout.contains("z_3"), "{stdout}");
    assert!(stdout.contains("z_4"), "{stdout}");
    assert!(!stdout.contains("col_e"), "{stdout}");
    assert!(!stdout.contains("f1_r4"), "{stdout}");
    assert!(!stdout.contains("f3_r0"), "{stdout}");
}

#[test]
fn test_parquet_max_rows_edge_cases() {
    let dir = TempDir::new("parquet_max_rows_edge");
    let file_path = dir.path().join("edge.parquet");

    let labels: Vec<String> = (0..20).map(|i| format!("row_{i:02}")).collect();
    let mut df = df!("label" => labels).unwrap();
    write_parquet(&file_path, &mut df);

    let out_one = plread_exe()
        .args(["parquet", file_path.to_str().unwrap(), "--max-rows", "1"])
        .output()
        .unwrap();
    assert!(out_one.status.success(), "{:?}", out_one);
    let stdout_one = String::from_utf8(out_one.stdout).unwrap();
    assert!(stdout_one.contains("Shape: 20 rows x 1 columns"), "{stdout_one}");
    assert!(stdout_one.contains("row_00"), "{stdout_one}");
    assert!(stdout_one.contains("…"), "{stdout_one}");
    assert!(!stdout_one.contains("row_19"), "{stdout_one}");

    let out_zero = plread_exe()
        .args(["parquet", file_path.to_str().unwrap(), "--max-rows", "0"])
        .output()
        .unwrap();
    assert!(out_zero.status.success(), "{:?}", out_zero);
    let stdout_zero = String::from_utf8(out_zero.stdout).unwrap();
    assert!(stdout_zero.contains("Shape: 20 rows x 1 columns"), "{stdout_zero}");
    assert!(stdout_zero.contains("…"), "{stdout_zero}");
    assert!(!stdout_zero.contains("row_00"), "{stdout_zero}");
    assert!(!stdout_zero.contains("row_19"), "{stdout_zero}");
}

#[test]
fn test_ipc_wide_projection() {
    let dir = TempDir::new("ipc_wide");
    let ipc_path = dir.path().join("wide.ipc");
    let stream_path = dir.path().join("wide.arrow");

    let cols: Vec<Column> = (0..15)
        .map(|c| Column::new(format!("col_{c:02}").into(), &[format!("v{c}_0"), format!("v{c}_1")]))
        .collect();
    let mut df = DataFrame::new_infer_height(cols).unwrap();
    write_ipc(&ipc_path, &mut df);
    write_ipc_stream(&stream_path, &mut df);

    for (subcmd, path) in [("ipc", &ipc_path), ("ipc-stream", &stream_path)] {
        let output = plread_exe()
            .args([subcmd, path.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(output.status.success(), "{subcmd}: {:?}", output);
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("Shape: 2 rows x 15 columns"), "{stdout}");
        assert!(stdout.contains("…"), "{stdout}");
        assert!(stdout.contains("col_00"), "{stdout}");
        assert!(stdout.contains("col_03"), "{stdout}");
        assert!(stdout.contains("col_11"), "{stdout}");
        assert!(stdout.contains("col_14"), "{stdout}");
        assert!(!stdout.contains("col_07"), "{stdout}");
    }
}

#[test]
fn test_ipc_stream_multifile_wide_projection() {
    let dir = TempDir::new("ipc_stream_wide_multi");
    let f1 = dir.path().join("s1.arrow");
    let f2 = dir.path().join("s2.arrow");

    let mut df1 = df!(
        "col_00" => ["a0", "a1"],
        "col_01" => [1i64, 2],
        "col_02" => [3i64, 4],
        "col_03" => [5i64, 6],
        "col_04" => [7i64, 8],
    )
    .unwrap();
    let mut df2 = df!(
        "col_05" => [9i64, 10],
        "col_06" => [11i64, 12],
        "col_07" => [13i64, 14],
        "col_08" => [15i64, 16],
        "col_09" => [17i64, 18],
        "col_10" => ["z0", "z1"],
    )
    .unwrap();
    write_ipc_stream(&f1, &mut df1);
    write_ipc_stream(&f2, &mut df2);

    let output = plread_exe()
        .args(["ipc-stream", f1.to_str().unwrap(), f2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Shape: 4 rows x 11 columns"), "{stdout}");
    assert!(stdout.contains("…"), "{stdout}");
    assert!(stdout.contains("col_00"), "{stdout}");
    assert!(stdout.contains("col_03"), "{stdout}");
    assert!(stdout.contains("col_07"), "{stdout}");
    assert!(stdout.contains("col_10"), "{stdout}");
    assert!(stdout.contains("a0"), "{stdout}");
    assert!(stdout.contains("z1"), "{stdout}");
    assert!(stdout.contains("null"), "{stdout}");
    assert!(!stdout.contains("col_04"), "{stdout}");
    assert!(!stdout.contains("col_05"), "{stdout}");
}

#[test]
fn test_extended_dtypes_f16_u128_extension() {
    let dir = TempDir::new("extended_dtypes");
    let parquet_path = dir.path().join("ext.parquet");
    let ipc_path = dir.path().join("ext.ipc");

    let f16_col = Series::new("f16_col".into(), &[1.5f32, 2.5])
        .cast(&DataType::Float16)
        .unwrap()
        .into_column();
    let u128_col = Series::new("u128_col".into(), &[100u128, 200u128]).into_column();
    let ext_type =
        polars_core::datatypes::extension::get_extension_type_or_generic("test.ext", &DataType::Int32, None);
    let ext_col = Series::new("ext_col".into(), &[7i32, 8])
        .into_extension(ext_type)
        .into_column();

    let mut ipc_df =
        DataFrame::new_infer_height(vec![f16_col.clone(), u128_col.clone(), ext_col.clone()])
            .unwrap();
    write_ipc(&ipc_path, &mut ipc_df);

    let ipc_output = plread_exe()
        .args(["ipc", ipc_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(ipc_output.status.success(), "ipc: {:?}", ipc_output);
    let ipc_stdout = String::from_utf8(ipc_output.stdout).unwrap();
    assert!(
        ipc_stdout.contains("Shape: 2 rows x 3 columns"),
        "{ipc_stdout}"
    );
    for expected in ["f16_col", "u128_col", "ext_col", "1.5", "200", "7", "8"] {
        assert!(
            ipc_stdout.contains(expected),
            "missing {expected} in:\n{ipc_stdout}"
        );
    }

    // polars-io 0.55.2 has a stale `D::Float16 => unreachable!()` under `#[cfg(debug_assertions)]`
    // in `parquet/read/read_impl.rs:36`, which only affects debug builds (not release binaries).
    let parquet_cols = if cfg!(debug_assertions) {
        vec![u128_col, ext_col]
    } else {
        vec![f16_col, u128_col, ext_col]
    };
    let expected_parquet_cols = parquet_cols.len();
    let mut parquet_df = DataFrame::new_infer_height(parquet_cols).unwrap();
    write_parquet(&parquet_path, &mut parquet_df);

    let parquet_output = plread_exe()
        .args(["parquet", parquet_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        parquet_output.status.success(),
        "parquet: {:?}",
        parquet_output
    );
    let parquet_stdout = String::from_utf8(parquet_output.stdout).unwrap();
    assert!(
        parquet_stdout.contains(&format!("Shape: 2 rows x {expected_parquet_cols} columns")),
        "{parquet_stdout}"
    );
    for expected in ["u128_col", "ext_col", "200", "7", "8"] {
        assert!(
            parquet_stdout.contains(expected),
            "missing {expected} in:\n{parquet_stdout}"
        );
    }
    if !cfg!(debug_assertions) {
        assert!(parquet_stdout.contains("f16_col"), "{parquet_stdout}");
        assert!(parquet_stdout.contains("1.5"), "{parquet_stdout}");
    }
}
