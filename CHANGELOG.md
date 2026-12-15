# 更新日志

本文件记录 `plread` 的所有重要版本变更。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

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

[1.2.0]: https://github.com/GreyRaphael/plread/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/GreyRaphael/plread/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/GreyRaphael/plread/releases/tag/v1.0.0
