#!/usr/bin/env zsh
set -euo pipefail

TMP_DIR="/tmp/lzsql-release"

echo "==> 0. 检查本地发布环境与 Git 状态..."

# 1. 检查是否在项目根目录
if [[ ! -f "Cargo.toml" ]]; then
  echo "错误: 请在项目根目录（包含 Cargo.toml）运行此脚本。"
  exit 1
fi

# 2. 检查 gh CLI 是否已安装及登录
if ! command -v gh >/dev/null 2>&1; then
  echo "错误: 未检测到 gh (GitHub CLI)，请先运行: brew install gh"
  exit 1
fi

if ! gh auth status >/dev/null 2>&1; then
  echo "错误: gh 尚未登录 GitHub，请先运行: gh auth login"
  exit 1
fi

# 3. 检查 rustup 及 macOS 双架构目标工具链
if ! command -v rustup >/dev/null 2>&1; then
  echo "错误: 未检测到 rustup，请确保已通过 rustup 安装 Rust 工具链。"
  exit 1
fi

INSTALLED_TARGETS=$(rustup target list --installed)
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  if ! echo "${INSTALLED_TARGETS}" | grep -qx "${target}"; then
    echo "错误: 缺少交叉编译目标 ${target}"
    echo "请先运行: rustup target add aarch64-apple-darwin x86_64-apple-darwin"
    exit 1
  fi
done

# 读取当前版本号
VERSION=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
TAG="v${VERSION}"

# 4. 检查 Cargo.toml 与 Cargo.lock 版本号是否一致（不一致则自动运行 cargo check 同步）
LOCK_VER=$(python3 -c '
import tomllib
data = tomllib.load(open("Cargo.lock", "rb"))
pkg = next((p for p in data.get("package", []) if p.get("name") == "sqlite-tui"), {})
print(pkg.get("version", ""))
')

if [[ "${VERSION}" != "${LOCK_VER}" ]]; then
  echo "提示: Cargo.toml (${VERSION}) 与 Cargo.lock (${LOCK_VER}) 版本不一致，正在自动运行 cargo check 同步..."
  cargo check --quiet
  echo "已同步更新 Cargo.lock，请先将 Cargo.toml 与 Cargo.lock 一并提交并推送后再运行发布脚本。"
  exit 1
fi

# 5. 检查 Git 工作区是否干净（无未提交修改）
if [[ -n "$(git status --porcelain)" ]]; then
  echo "错误: 当前 Git 工作区存在未提交的修改，请先 git commit 并 git push 后再发布。"
  exit 1
fi

# 6. 检查本地提交是否已全部推送到远程跟踪分支
UPSTREAM=$(git rev-parse --abbrev-ref --symbolic-full-name @{u} 2>/dev/null || true)
if [[ -z "${UPSTREAM}" ]]; then
  echo "错误: 当前分支未关联远程分支，请先执行 git push -u origin <branch>。"
  exit 1
fi

UNPUSHED_COUNT=$(git rev-list --count "${UPSTREAM}..HEAD")
if [[ "${UNPUSHED_COUNT}" -gt 0 ]]; then
  echo "错误: 本地有 ${UNPUSHED_COUNT} 个提交尚未推送到 ${UPSTREAM}，请先运行 git push。"
  exit 1
fi

# 7. 检查本地或远程是否已存在同名标签（输入 yes 允许覆盖，默认回车退出）
LOCAL_TAG_EXISTS=false
REMOTE_TAG_EXISTS=false
if git rev-parse "${TAG}" >/dev/null 2>&1; then
  LOCAL_TAG_EXISTS=true
fi
if git ls-remote --tags origin "refs/tags/${TAG}" | grep -q "${TAG}"; then
  REMOTE_TAG_EXISTS=true
fi

FORCE_OVERWRITE=false
if [[ "${LOCAL_TAG_EXISTS}" == "true" || "${REMOTE_TAG_EXISTS}" == "true" ]]; then
  ans=""
  read "ans?标签 ${TAG} 已存在，是否强制覆盖重新发布？[yes/No] "
  if [[ "${ans}" != "yes" ]]; then
    echo "已取消发布。"
    exit 0
  fi
  FORCE_OVERWRITE=true
fi

echo "==> 1. 开始本地交叉编译 ${TAG} (arm64 + x86_64)..."
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

echo "==> 2. 打包二进制与计算 SHA256..."
rm -rf "${TMP_DIR}"
mkdir -p "${TMP_DIR}/arm64" "${TMP_DIR}/x64" "${TMP_DIR}/out"

cp target/aarch64-apple-darwin/release/lzsql LICENSE README.md "${TMP_DIR}/arm64/"
cp target/x86_64-apple-darwin/release/lzsql LICENSE README.md "${TMP_DIR}/x64/"

tar -czvf "${TMP_DIR}/out/lazysqlite-macos-arm64.tar.gz" -C "${TMP_DIR}/arm64" .
tar -czvf "${TMP_DIR}/out/lazysqlite-macos-x86_64.tar.gz" -C "${TMP_DIR}/x64" .

(
  cd "${TMP_DIR}/out"
  shasum -a 256 lazysqlite-macos-arm64.tar.gz > lazysqlite-macos-arm64.tar.gz.sha256
  shasum -a 256 lazysqlite-macos-x86_64.tar.gz > lazysqlite-macos-x86_64.tar.gz.sha256
)

ARM64_SHA=$(awk '{print $1}' "${TMP_DIR}/out/lazysqlite-macos-arm64.tar.gz.sha256")
X86_64_SHA=$(awk '{print $1}' "${TMP_DIR}/out/lazysqlite-macos-x86_64.tar.gz.sha256")

echo ""
echo "------------------------------------------------------------"
echo "准备发布版本: ${TAG}"
echo "arm64  SHA256: ${ARM64_SHA}"
echo "x86_64 SHA256: ${X86_64_SHA}"
echo "------------------------------------------------------------"
WORKFLOW_STATE=$(gh api repos/bibugo/sqlite-tui/actions/workflows/release.yml --jq .state 2>/dev/null || echo "")
if [[ "${WORKFLOW_STATE}" == "active" ]]; then
  echo "⚠️  提醒：检测到云端 GitHub Actions (release.yml) 仍处于开启状态，确认发布后将自动为你禁用。"
fi

if read -qs "?编译打包完毕，确认推送标签、发布 Release 并更新 Homebrew？[y/N] "; then
  echo "y"
else
  echo "n"
  echo "已暂停发布（编译产物保留在 ${TMP_DIR}/out）。"
  exit 0
fi

if [[ "${WORKFLOW_STATE}" == "active" ]]; then
  echo "==> 正在自动禁用云端自动编译工作流 (release.yml)..."
  gh workflow disable release.yml --repo "bibugo/sqlite-tui"
  echo "✅ 云端工作流已禁用。"
fi

echo "==> 3. 创建并推送版本标签 ${TAG}..."
if [[ "${FORCE_OVERWRITE}" == "true" ]]; then
  gh release delete "${TAG}" --repo "bibugo/sqlite-tui" --cleanup-tag --yes >/dev/null 2>&1 || true
  git tag -f "${TAG}"
  git push -f origin "${TAG}"
else
  git tag "${TAG}"
  git push origin "${TAG}"
fi

echo "==> 4. 发布 GitHub Release ${TAG}..."
gh release create "${TAG}" \
  --repo "bibugo/sqlite-tui" \
  --title "${TAG}" \
  --generate-notes \
  "${TMP_DIR}/out/lazysqlite-macos-arm64.tar.gz" \
  "${TMP_DIR}/out/lazysqlite-macos-arm64.tar.gz.sha256" \
  "${TMP_DIR}/out/lazysqlite-macos-x86_64.tar.gz" \
  "${TMP_DIR}/out/lazysqlite-macos-x86_64.tar.gz.sha256"

echo "==> 5. 更新 Homebrew Tap (bibugo/homebrew-tap)..."
gh repo clone "bibugo/homebrew-tap" "${TMP_DIR}/tap-repo"
mkdir -p "${TMP_DIR}/tap-repo/Formula"

cat << EOF > "${TMP_DIR}/tap-repo/Formula/lazysqlite.rb"
class Lazysqlite < Formula
  desc "Lightweight, fast, read-only terminal SQLite browser built with Rust"
  homepage "https://github.com/bibugo/sqlite-tui"
  version "${VERSION}"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/bibugo/sqlite-tui/releases/download/v${VERSION}/lazysqlite-macos-arm64.tar.gz"
      sha256 "${ARM64_SHA}"
    else
      url "https://github.com/bibugo/sqlite-tui/releases/download/v${VERSION}/lazysqlite-macos-x86_64.tar.gz"
      sha256 "${X86_64_SHA}"
    end
  end

  def install
    bin.install "lzsql"
  end

  test do
    assert_match "lzsql", shell_output("#{bin}/lzsql --version")
  end
end
EOF

(
  cd "${TMP_DIR}/tap-repo"
  git add Formula/lazysqlite.rb
  git commit -m "lazysqlite ${VERSION}"
  git push
)

echo "==> 🎉 ${TAG} 发布与 Homebrew 更新全部完成！运行 brew update && brew upgrade lazysqlite 即可升级。"
