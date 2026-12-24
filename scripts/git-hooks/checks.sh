# Shared checks for the git hooks. Sourced, not executed.

PROJECT_EMAIL="karantin.game@inbox.ru"
TOOL_ATTRIBUTION='^co-authored-by:.*(claude|anthropic)|generated with .*claude'
HOOKS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export PATH="$PATH:/opt/homebrew/bin:/opt/homebrew/opt/rustup/bin"

reject() {
    echo "BLOCKED: $1" >&2
    exit 1
}

# Prints changed paths one per line. With -z git does not put quotes around unusual names,
# which would hide them from the patterns.
changed_paths() {
    set -o pipefail
    git "$@" -z --name-only --no-renames --diff-filter=ACMT | LC_ALL=C tr '\0' '\n'
}

require_no_forbidden_paths() {
    local paths="$1" found status
    [ -z "$paths" ] && return 0
    found="$(printf '%s\n' "$paths" | LC_ALL=C grep -Ei -f "$HOOKS_DIR/forbidden-paths.txt")"
    status=$?
    [ "$status" -gt 1 ] && reject "cannot read the list of forbidden paths"
    [ -n "$found" ] && reject "these files must stay local:
$found"
    return 0
}

require_project_email() {
    local email="$1" where="$2"
    [ "$email" = "$PROJECT_EMAIL" ] || reject "$where does not use $PROJECT_EMAIL"
}

require_no_tool_attribution() {
    local message="$1" where="$2"
    if printf '%s\n' "$message" | grep -Eiq "$TOOL_ATTRIBUTION"; then
        reject "remove the tool attribution from $where"
    fi
}

require_gitleaks() {
    command -v gitleaks >/dev/null || reject "gitleaks is not installed: brew install gitleaks"
}
