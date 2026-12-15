use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use polars_core::functions::concat_df_diagonal;
use polars_core::prelude::*;
use polars_io::prelude::*;

use crate::cli::Format;

/// Preview slice of the input dataset along with its true total dimensions.
pub struct PreviewData {
    pub df: DataFrame,
    pub total_rows: usize,
    pub total_cols: usize,
}

struct ColumnPlan {
    visible_cols: Vec<(PlSmallStr, DataType)>,
    n_first: usize,
    has_omitted_cols: bool,
}

struct ParquetFileMeta {
    path: PathBuf,
    metadata: FileMetadataRef,
    num_rows: usize,
    schema: Schema,
}

#[derive(Copy, Clone)]
enum IpcKind {
    File,
    Stream,
}

fn open_file(path: &Path) -> PolarsResult<File> {
    File::open(path).map_err(|e| {
        PolarsError::ComputeError(format!("Cannot open '{}': {}", path.display(), e).into())
    })
}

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

fn merge_union_schema(
    union_cols: &mut Vec<(PlSmallStr, DataType)>,
    seen: &mut PlHashSet<PlSmallStr>,
    schema: &Schema,
) {
    for (name, dtype) in schema.iter() {
        if seen.insert(name.clone()) {
            union_cols.push((name.clone(), dtype.clone()));
        }
    }
}

fn plan_columns(union_cols: &[(PlSmallStr, DataType)], max_cols: usize) -> ColumnPlan {
    let total_cols = union_cols.len();
    if total_cols <= max_cols {
        return ColumnPlan {
            visible_cols: union_cols.to_vec(),
            n_first: total_cols,
            has_omitted_cols: false,
        };
    }

    let effective_max = max_cols.max(1);
    let n_first = effective_max.div_ceil(2);
    let n_last = effective_max / 2;
    let mut visible_cols = Vec::with_capacity(n_first + n_last);
    visible_cols.extend(union_cols[..n_first].iter().cloned());
    visible_cols.extend(union_cols[total_cols - n_last..].iter().cloned());

    ColumnPlan {
        visible_cols,
        n_first,
        has_omitted_cols: true,
    }
}

fn visible_col_set(visible_cols: &[(PlSmallStr, DataType)]) -> PlHashSet<&str> {
    visible_cols
        .iter()
        .map(|(name, _)| name.as_str())
        .collect()
}

fn projection_indices(file_schema: &Schema, visible_set: &PlHashSet<&str>) -> Vec<usize> {
    file_schema
        .iter()
        .enumerate()
        .filter_map(|(idx, (name, _))| visible_set.contains(name.as_str()).then_some(idx))
        .collect()
}

fn build_target_schema(
    visible_cols: &[(PlSmallStr, DataType)],
    decoded_dfs: &[&DataFrame],
) -> Schema {
    let mut decoded_dtypes: PlHashMap<&str, &DataType> =
        PlHashMap::with_capacity(visible_cols.len());
    for df in decoded_dfs {
        for col in df.columns() {
            decoded_dtypes
                .entry(col.name().as_str())
                .or_insert_with(|| col.dtype());
        }
    }

    visible_cols
        .iter()
        .map(|(name, fallback_dt)| {
            let dt = decoded_dtypes
                .get(name.as_str())
                .copied()
                .unwrap_or(fallback_dt);
            (name.clone(), dt.clone())
        })
        .collect()
}

/// Insert a 1-column placeholder at `n_first` so polars' formatter prints `…` between head and tail columns.
fn insert_omitted_col_placeholder(df: DataFrame, n_first: usize) -> PolarsResult<DataFrame> {
    let height = df.height();
    let mut name = PlSmallStr::from_static("__plread_omitted__");
    let mut suffix = 0usize;
    while df.column(name.as_str()).is_ok() {
        name = PlSmallStr::from_string(format!("__plread_omitted_{suffix}__"));
        suffix += 1;
    }

    let mut cols = df.into_columns();
    let idx = n_first.min(cols.len());
    cols.insert(idx, Column::full_null(name, height, &DataType::Null));
    DataFrame::new(height, cols)
}

fn read_parquet_range(
    files: &[ParquetFileMeta],
    range_start: usize,
    range_len: usize,
    visible_set: &PlHashSet<&str>,
    needs_projection: bool,
) -> PolarsResult<Vec<DataFrame>> {
    let mut dfs = Vec::new();
    if range_len == 0 {
        return Ok(dfs);
    }

    let range_end = range_start.saturating_add(range_len);
    let mut file_start = 0usize;

    for meta in files {
        let file_end = file_start + meta.num_rows;
        if file_end <= range_start {
            file_start = file_end;
            continue;
        }
        if file_start >= range_end {
            break;
        }

        let local_start = range_start.saturating_sub(file_start);
        let local_end = (range_end - file_start).min(meta.num_rows);
        let local_len = local_end - local_start;

        if local_len > 0 {
            let proj = if needs_projection {
                let indices = projection_indices(&meta.schema, visible_set);
                if indices.is_empty() {
                    dfs.push(DataFrame::new(local_len, Vec::new())?);
                    file_start = file_end;
                    continue;
                }
                Some(indices)
            } else {
                None
            };

            let file = open_file(&meta.path)?;
            let mut reader = ParquetReader::new(file)
                .with_slice(Some((local_start, local_len)))
                .with_projection(proj);
            reader.set_metadata(meta.metadata.clone());
            dfs.push(reader.finish()?);
        }

        file_start = file_end;
    }

    Ok(dfs)
}

fn read_parquet_preview(
    paths: &[PathBuf],
    max_rows: usize,
    max_cols: usize,
) -> PolarsResult<PreviewData> {
    let mut files = Vec::with_capacity(paths.len());
    let mut union_cols = Vec::new();
    let mut seen = PlHashSet::new();
    let mut total_rows = 0usize;

    for path in paths {
        let file = open_file(path)?;
        let mut reader = ParquetReader::new(file);
        let metadata = reader.get_metadata()?.clone();
        let num_rows = metadata.num_rows;
        let schema = Schema::from_arrow_schema(reader.schema()?.as_ref());
        total_rows += num_rows;
        merge_union_schema(&mut union_cols, &mut seen, &schema);
        files.push(ParquetFileMeta {
            path: path.clone(),
            metadata,
            num_rows,
            schema,
        });
    }

    let total_cols = union_cols.len();
    let col_plan = plan_columns(&union_cols, max_cols);

    if total_rows == 0 {
        return Ok(PreviewData {
            df: DataFrame::empty(),
            total_rows: 0,
            total_cols,
        });
    }

    if max_rows == 0 {
        let schema: Schema = col_plan.visible_cols.iter().cloned().collect();
        let mut df = DataFrame::full_null(&schema, 1);
        if col_plan.has_omitted_cols {
            df = insert_omitted_col_placeholder(df, col_plan.n_first)?;
        }
        return Ok(PreviewData {
            df,
            total_rows,
            total_cols,
        });
    }

    let visible_set = visible_col_set(&col_plan.visible_cols);
    let has_omitted_rows = total_rows > max_rows;
    let mut head_dfs = if has_omitted_rows {
        let head_n = max_rows.div_ceil(2);
        read_parquet_range(&files, 0, head_n, &visible_set, col_plan.has_omitted_cols)?
    } else {
        read_parquet_range(
            &files,
            0,
            total_rows,
            &visible_set,
            col_plan.has_omitted_cols,
        )?
    };

    let tail_dfs = if has_omitted_rows {
        let tail_n = max_rows / 2;
        read_parquet_range(
            &files,
            total_rows - tail_n,
            tail_n,
            &visible_set,
            col_plan.has_omitted_cols,
        )?
    } else {
        Vec::new()
    };

    let mut df = if !has_omitted_rows
        && files.len() == 1
        && head_dfs.len() == 1
        && head_dfs[0].width() == col_plan.visible_cols.len()
    {
        head_dfs.pop().unwrap()
    } else {
        let decoded_refs: Vec<&DataFrame> = head_dfs.iter().chain(tail_dfs.iter()).collect();
        let target_schema = build_target_schema(&col_plan.visible_cols, &decoded_refs);
        let mut parts = Vec::with_capacity(head_dfs.len() + tail_dfs.len() + 2);
        parts.push(DataFrame::empty_with_schema(&target_schema));
        parts.extend(head_dfs);
        if has_omitted_rows {
            // 1 null row ensures height == max_rows + 1 so fmt.rs inserts `…` without reading it.
            parts.push(DataFrame::full_null(&target_schema, 1));
        }
        parts.extend(tail_dfs);
        concat_df_diagonal(&parts)?
    };

    if col_plan.has_omitted_cols {
        df = insert_omitted_col_placeholder(df, col_plan.n_first)?;
    }

    Ok(PreviewData {
        df,
        total_rows,
        total_cols,
    })
}

fn read_ipc_schema(path: &Path, kind: IpcKind) -> PolarsResult<Schema> {
    let file = open_file(path)?;
    match kind {
        IpcKind::File => {
            let arrow_schema = IpcReader::new(file).schema()?;
            Ok(Schema::from_arrow_schema(arrow_schema.as_ref()))
        },
        IpcKind::Stream => IpcStreamReader::new(BufReader::new(file)).schema(),
    }
}

fn finish_ipc_reader(
    path: &Path,
    kind: IpcKind,
    projection: Option<Vec<usize>>,
) -> PolarsResult<DataFrame> {
    let file = open_file(path)?;
    match kind {
        IpcKind::File => IpcReader::new(file)
            .with_projection(projection)
            .set_rechunk(false)
            .finish(),
        IpcKind::Stream => IpcStreamReader::new(BufReader::new(file))
            .with_projection(projection)
            .set_rechunk(false)
            .finish(),
    }
}

fn read_ipc_family_preview(
    paths: &[PathBuf],
    kind: IpcKind,
    max_cols: usize,
) -> PolarsResult<PreviewData> {
    if paths.len() == 1 && matches!(kind, IpcKind::Stream) {
        let mut reader = IpcStreamReader::new(BufReader::new(open_file(&paths[0])?));
        let schema = reader.schema()?;
        let total_cols = schema.len();
        let union_cols: Vec<(PlSmallStr, DataType)> = schema
            .iter()
            .map(|(name, dtype)| (name.clone(), dtype.clone()))
            .collect();
        let col_plan = plan_columns(&union_cols, max_cols);
        if col_plan.has_omitted_cols {
            let visible_set = visible_col_set(&col_plan.visible_cols);
            let proj = projection_indices(&schema, &visible_set);
            reader = reader.with_projection(Some(proj));
        }
        let mut df = reader.set_rechunk(false).finish()?;
        let total_rows = df.height();
        if total_rows > 0 && col_plan.has_omitted_cols {
            df = insert_omitted_col_placeholder(df, col_plan.n_first)?;
        }
        return Ok(PreviewData {
            df,
            total_rows,
            total_cols,
        });
    }

    let mut file_schemas = Vec::with_capacity(paths.len());
    let mut union_cols = Vec::new();
    let mut seen = PlHashSet::new();

    for path in paths {
        let schema = read_ipc_schema(path, kind)?;
        merge_union_schema(&mut union_cols, &mut seen, &schema);
        file_schemas.push(schema);
    }

    let total_cols = union_cols.len();
    let col_plan = plan_columns(&union_cols, max_cols);
    let visible_set = visible_col_set(&col_plan.visible_cols);

    let mut dfs = Vec::with_capacity(paths.len());
    for (path, file_schema) in paths.iter().zip(file_schemas.iter()) {
        let df = if !col_plan.has_omitted_cols || file_schema.is_empty() {
            finish_ipc_reader(path, kind, None)?
        } else {
            let proj = projection_indices(file_schema, &visible_set);
            if proj.is_empty() {
                let first_col = finish_ipc_reader(path, kind, Some(vec![0]))?;
                DataFrame::new(first_col.height(), Vec::new())?
            } else {
                finish_ipc_reader(path, kind, Some(proj))?
            }
        };
        dfs.push(df);
    }

    let mut df = if dfs.len() == 1 {
        dfs.pop().unwrap()
    } else {
        let decoded_refs: Vec<&DataFrame> = dfs.iter().collect();
        let target_schema = build_target_schema(&col_plan.visible_cols, &decoded_refs);
        let mut parts = Vec::with_capacity(dfs.len() + 1);
        parts.push(DataFrame::empty_with_schema(&target_schema));
        parts.extend(dfs);
        concat_df_diagonal(&parts)?
    };

    let total_rows = df.height();
    if total_rows > 0 && col_plan.has_omitted_cols {
        df = insert_omitted_col_placeholder(df, col_plan.n_first)?;
    }

    Ok(PreviewData {
        df,
        total_rows,
        total_cols,
    })
}

/// Read Arrow IPC, IPC Stream, or Parquet files according to `format`.
pub fn read(format: &Format, max_rows: usize, max_cols: usize) -> PolarsResult<PreviewData> {
    let patterns = match format {
        Format::Ipc(args) | Format::IpcStream(args) | Format::Parquet(args) => &args.patterns,
    };
    let paths = expand_globs(patterns)?;

    match format {
        Format::Parquet(_) => read_parquet_preview(&paths, max_rows, max_cols),
        Format::Ipc(_) => read_ipc_family_preview(&paths, IpcKind::File, max_cols),
        Format::IpcStream(_) => read_ipc_family_preview(&paths, IpcKind::Stream, max_cols),
    }
}
