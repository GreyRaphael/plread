# plread

基于 Polars 的 CLI 工具，快速预览 Arrow IPC / IPC Stream / Parquet 文件。

## 安装

```bash
cargo install --git https://github.com/GreyRaphael/plread.git --tag v1.1.0
```

或从 [Releases](https://github.com/GreyRaphael/plread/releases) 页面下载预编译二进制。

## 用法

```bash
# 读取 IPC 文件（支持带引号的 glob，也支持 shell 展开的多文件参数）
plread ipc "data/*.feather"
plread ipc data/*.feather

# 读取 IPC Stream 文件
plread ipc-stream "logs/*.arrow"

# 读取 Parquet 文件
plread parquet "data/*.parquet"
plread parquet file1.parquet file2.parquet

# 控制最大显示行数（默认 10）
plread ipc big.feather --max-rows 20
```

## 参数

| 参数 | 默认值 | 说明 |
|------|--------|------|
| `--max-rows N` | 10 | 最大显示行数（由 `POLARS_FMT_MAX_ROWS` 控制，子命令前后均可指定） |

## 列显示策略

程序自动检测终端宽度，动态计算最大显示列数：

- `POLARS_TABLE_WIDTH` = 终端实际宽度（fallback 120）
- `POLARS_FMT_MAX_COLS` = `max(terminal_width / 15, 1)`（每列约 15 字符宽，至少显示 1 列）

终端越宽，显示的列越多。超出部分由 polars 自动截断并显示 `…`。

## 架构

三个子命令均统一采用 `glob::glob` + eager reader 读取，同时兼容带引号的 glob 表达式与 shell 展开的多文件路径参数：

| 子命令 | 实现方式 | 多文件合并 |
|--------|---------|------------|
| `ipc` | `glob::glob()` → `IpcReader` | 单文件直出，多文件 `concat_df_diagonal` |
| `ipc-stream` | `glob::glob()` → `IpcStreamReader` | 单文件直出，多文件 `concat_df_diagonal` |
| `parquet` | `glob::glob()` → `ParquetReader` | 单文件直出，多文件 `concat_df_diagonal` |

多文件或 glob 匹配多个文件时会自动纵向合并（`concat_df_diagonal`），列存在差异时自动补 `null`。

## 构建

```bash
cargo build --release
```
