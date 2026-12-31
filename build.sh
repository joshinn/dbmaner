#!/usr/bin/env bash
# 一键构建 dbManer：前端构建与测试 → Rust 质量门槛 → release 单文件可执行程序。
# 用法：
#   ./build.sh              # 使用 Cargo.toml 版本号
#   ./build.sh v1.2.3       # 将指定版本注入 dbManer --version
set -euo pipefail

cd "$(dirname "$0")"

VERSION="${1:-${DBMANER_BUILD_VERSION:-}}"

step() {
  printf '\n====> %s\n' "$*"
}

step "构建并测试前端"
(
  cd web
  npm ci
  npm run build
  npm test
)

step "检查 Rust 代码格式"
cargo fmt --check

step "运行 Clippy"
cargo clippy --all-targets -- -D warnings

step "运行 Rust 测试"
cargo test

step "编译 release 可执行文件"
if [ -n "$VERSION" ]; then
  echo "注入版本号: $VERSION"
  DBMANER_BUILD_VERSION="$VERSION" cargo build --release
else
  cargo build --release
fi

step "构建完成"
ls -lh target/release/dbManer
echo "可执行文件: $(pwd)/target/release/dbManer"
echo "运行示例:   ./target/release/dbManer"
