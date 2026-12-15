# 更新日志

本文件记录 `plread` 的所有重要版本变更。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [1.3.0] - 2026-12-15

升级核心依赖至 Polars 0.55，实现大文件按需预览性能优化，并扩展更多数据类型支持。

### 性能优化

- **Parquet 首尾行切片与全格式列投影按需预览**：Parquet 改为先扫描 Footer 元数据并复用 `FileMetadataRef`，仅按 `--max-rows` 读取首尾必要行区间（`with_slice`），并结合终端宽度对 Parquet / Arrow IPC / IPC Stream 三种格式按需列投影（`with_projection`），大幅降低大文件与宽表预览时的 I/O 与内存占用，同时保持原始总行列数（`Shape`）与 `…` 省略渲染完全一致。
- **关闭 IPC 读取器默认 `rechunk`**：为 `IpcReader` 与 `IpcStreamReader` 关闭默认 `rechunk`，避免只读预览多 batch 文件时触发整份内存重排拷贝。

### 新增与更新

- **扩展数据类型支持**：在 `polars-core` 中新增启用 `dtype-f16`、`dtype-u128` 与 `dtype-extension`（零新增外部 crate），支持预览 `Float16`、`UInt128` 及 Arrow Extension 类型列。
- **核心依赖升级**：将 `polars-core` / `polars-io` 升级至 `0.55.2`，`clap` 更新至 `4.6.10`，`glob` 更新至 `0.3.4`，同步更新 `Cargo.lock` 并修复底层传递依赖（`zstd`/`zstd-safe`/`memmap2`/`rustix` 等）的多项 RustSec 告警。

### 测试

- 在 `tests/integration.rs` 新增 6 项端到端集成测试，覆盖宽表与长表 Parquet 按需预览、多文件跨切片斜向合并、`--max-rows 0/1` 边界、宽表 IPC 与多文件宽表 IPC Stream 列投影，以及 `Float16`/`UInt128`/Arrow Extension 类型预览（合计 14 项集成测试）。

## [1.2.0] - 2026-12-15

对项目依赖、CLI 参数结构、读取模块、线程安全与集成测试进行了全面精简与优化。

### 新增与优化

- **依赖大幅瘦身**：从聚合 `polars` crate 迁移至精确裁剪的 `polars-core` 与 `polars-io`（关闭默认特性），移除 `polars-lazy`、`polars-stream`、`polars-ops`、`tokio`、`reqwest`、`object_store`、`ring`、`crossterm`、`csv` 等冗余依赖，去重依赖 crate 由 268 个降至 135 个（`Cargo.lock` 包数由 375 个降至 189 个）。
- **扩展数据类型支持**：启用 `dtype-date`、`dtype-datetime`、`dtype-duration`、`dtype-time`、`dtype-categorical`、`dtype-i8`、`dtype-i16`、`dtype-u8`、`dtype-u16`、`dtype-struct`、`dtype-decimal`、`dtype-array`。
- **CLI 参数优化**：将 `--max-rows` 设为全局参数（子命令前后均可指定），位置参数支持多文件输入，同时兼容带引号的 glob 表达式（如 `"data/*.parquet"`）与 shell 展开的多文件参数（如 `data/*.parquet`）。
- **读取模块合并**：将原 `src/reader/` 多文件合并为统一的 `src/reader.rs`；已有文件直传路径优先跳过 glob 解析，单文件直出免去多余列克隆，多文件统一通过 `concat_df_diagonal` 纵向合并。
- **Release 构建优化**：新增 `[profile.release]` 配置（`lto = "thin"`、`codegen-units = 1`、`strip = true`）以减小发布二进制体积。

### 修复

- **消除环境变量设置线程安全隐患**：将 `POLARS_*` 环境变量初始化提前至程序启动早期（任何 Polars 读取及 Rayon 线程池创建之前），避免多线程环境下调用 `std::env::set_var` 的未定义行为风险。
- **防止窄终端列数为零**：终端宽度小于 15 时，最大显示列数计算保底为 `1`（`(width / 15).max(1)`）。
- **完善 glob 处理**：不再静默忽略 `glob::glob` 遍历错误，并过滤子目录，避免将目录误作数据文件读取。

### 测试

- 在 `tests/integration.rs` 新增 5 项端到端集成测试，覆盖 Parquet 读写与 `--max-rows` 截断、`i8` 与 `Date` 类型展示、IPC glob 多文件斜向合并、IPC Stream 多位置参数合并、空 DataFrame 警告以及 glob 跳过子目录场景（合计 8 项集成测试）。

## [1.1.0] - 2026-06-10

- 根据终端宽度动态计算 `POLARS_TABLE_WIDTH` 与 `POLARS_FMT_MAX_COLS`，简化列显示控制逻辑。

## [1.0.0] - 2026-06-10

- 首个正式版本发布，支持通过命令行快速预览 Arrow IPC、IPC Stream 与 Parquet 文件，并提供多平台 GitHub Actions Release 自动化构建。

[1.3.0]: https://github.com/GreyRaphael/plread/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/GreyRaphael/plread/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/GreyRaphael/plread/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/GreyRaphael/plread/releases/tag/v1.0.0
