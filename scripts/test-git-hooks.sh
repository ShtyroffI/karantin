#!/bin/bash
# Proves in a throwaway repository that the git hooks stop what they must stop.
set -u
source_dir="$(cd "$(dirname "$0")/.." && pwd)"
sandbox="$(mktemp -d)"
trap 'rm -rf "$sandbox"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null
failures=0

expect() {
    local wanted="$1" title="$2"; shift 2
    if "$@" >"$sandbox/output" 2>&1; then actual=pass; else actual=block; fi
    # A blocked case must be blocked by a hook, not by some unrelated error.
    if [ "$actual" = block ] && ! grep -q "BLOCKED:" "$sandbox/output"; then actual=error; fi
    if [ "$actual" = "$wanted" ]; then
        echo "ok    $title"
    else
        echo "FAIL  $title: wanted $wanted, got $actual"; cat "$sandbox/output"
        failures=$((failures + 1))
    fi
}

commit_file() {
    mkdir -p "$(dirname "$1")" && printf '%s\n' "$2" >"$1" && git add -f "$1" && git commit -qm "${3:-Add file}"
}
undo() { git reset -q --hard && git clean -fdxq -e scripts; }
smuggle() { git -c core.hooksPath=/dev/null commit -qm "$1"; }
push() { git push -q origin HEAD:main; }

git init -q --bare "$sandbox/remote.git"
git init -q -b main "$sandbox/work" && cd "$sandbox/work" || exit 1
mkdir scripts && cp -R "$source_dir/scripts/git-hooks" scripts/ && cp "$source_dir/.gitignore" .
git config core.hooksPath scripts/git-hooks
git config user.name tester
git config user.email karantin.game@inbox.ru
git remote add origin "$sandbox/remote.git"

expect pass "ordinary file" commit_file src/city.rs "fn main() {}"
for path in .env config/.env.local target/debug/app vendor/lib.rs .claude/settings.json \
            CLAUDE.md docs/plan.md docs/specs/0.1.0.md data/raw/city.json server.pem \
            prod.env .env/keys 'docs/a"b.md' 'docs/план игры.md'; do
    expect block "commit $path" commit_file "$path" "x"
    undo
done

fake_token="ghp_$(printf 'aB3dE5fG7hJ9kL1mN3pQ5rS7tU9vW1xY3z' | cut -c1-34)Zq"
expect block "commit a token" commit_file src/token.rs "let token = \"$fake_token\";"
undo
expect block "tool attribution" commit_file src/a.rs "x" "Add

Co-Authored-By: Claude <noreply@anthropic.com>"
undo
git config user.email someone@example.com
expect block "commit with another email" commit_file src/b.rs "x"
undo
git config user.email karantin.game@inbox.ru

expect pass "push clean commits" push

base="$(git rev-parse HEAD)"
echo "x" >.env && git add -f .env && smuggle "Hidden env"
git rm -q .env && smuggle "Remove env"
expect block "push history with a removed .env" push
git reset -q --hard "$base"
echo "let token = \"$fake_token\";" >token.rs && git add token.rs && smuggle "Hidden token"
expect block "push a token" push
git reset -q --hard "$base"
echo "y" >c.rs && git add c.rs
GIT_AUTHOR_EMAIL=someone@example.com smuggle "Other email"
expect block "push another email" push
git reset -q --hard "$base"
echo "z" >d.rs && git add d.rs && smuggle "Add

Co-Authored-By: Claude <noreply@anthropic.com>"
expect block "push tool attribution" push
expect block "push it as a new branch" git push -q origin HEAD:refs/heads/other
# As if a private remote already had this commit.
git update-ref refs/remotes/private/main HEAD
expect block "push what only a private remote has" push
git reset -q --hard "$base"
git tag -a stray -m "Stray" "$(echo secret | git hash-object -w --stdin)"
expect block "push a tag without a commit" git push -q origin stray
git tag -a v0 -m "Version"
expect pass "push an ordinary tag" git push -q origin v0

[ "$failures" -eq 0 ] && echo "All hook checks passed" || { echo "$failures failed"; exit 1; }
