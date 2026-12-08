#!/usr/bin/env bash
# Builds the documentation site into target/docs-site: the pages listed in
# docs/SUMMARY.md with mdBook, and the API with rustdoc under api/. Fails if a
# link inside the site does not resolve. Needs mdbook, lychee and jq on PATH.
set -euo pipefail

readonly REPO_URL="https://github.com/isomancy-project/isomancy"

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
site="$root/target/docs-site"
staging="$root/target/docs-site-src"

for tool in mdbook lychee cargo git jq; do
    if ! command -v "$tool" >/dev/null; then
        echo "error: $tool is not installed. See the README's \"Build and test\" section." >&2
        exit 1
    fi
done

commit="$(git -C "$root" rev-parse HEAD)"
# Links may only lead to files that Git tracks, and to their directories.
files="$(git -C "$root" ls-files)"

# The pages, relative to the repository root, in sidebar order.
pages=()
while IFS= read -r page; do
    pages+=("$page")
done < <(sed -n 's/^.*\](\([^)]*\.md\)).*$/\1/p' "$root/docs/SUMMARY.md" |
    while IFS= read -r link; do realpath -m --relative-to="$root" "$root/docs/$link"; done)

rm -rf "$site" "$staging"
mkdir -p "$site" "$staging"
cp "$root/docs/book.toml" "$staging/"

# The sidebar, with its links relative to the repository root, and a page that
# leads to the API.
awk -v pages="$(printf '%s\n' "${pages[@]}")" '
    BEGIN { split(pages, list, "\n") }
    match($0, /\]\([^)]*\.md\)/) {
        $0 = substr($0, 1, RSTART + 1) list[++n] substr($0, RSTART + RLENGTH - 1)
    }
    { print }
    END { print "\n- [API reference](api.md)" }
' "$root/docs/SUMMARY.md" >"$staging/SUMMARY.md"
printf '# API reference\n\nSee the [API reference](api/isomancy/index.html).\n' >"$staging/api.md"

# Copies each page, and turns links to files that are not pages into links to
# GitHub. Code blocks and inline code are copied unchanged. A link to a file
# that Git does not track is an error.
broken=0
for page in "${pages[@]}"; do
    mkdir -p "$staging/$(dirname "$page")"
    awk -v page="$page" -v dir="$(dirname "$page")" -v base="$REPO_URL" \
        -v commit="$commit" -v pages="$(printf '%s\n' "${pages[@]}")" -v files="$files" '
        function normalize(path,    parts, n, i, out, depth, result) {
            n = split(path, parts, "/")
            depth = 0
            for (i = 1; i <= n; i++) {
                if (parts[i] == "" || parts[i] == ".") continue
                if (parts[i] == "..") {
                    if (depth == 0) return ""
                    depth--
                } else {
                    out[++depth] = parts[i]
                }
            }
            result = ""
            for (i = 1; i <= depth; i++) result = result (i > 1 ? "/" : "") out[i]
            return result
        }
        function rewrite(target,    path, anchor, hash, resolved, kind) {
            if (target ~ /^[a-zA-Z][a-zA-Z0-9+.-]*:/ || target ~ /^#/) return target
            hash = index(target, "#")
            path = hash ? substr(target, 1, hash - 1) : target
            anchor = hash ? substr(target, hash) : ""
            resolved = normalize(dir "/" path)
            if (resolved in is_page) return target
            if (resolved in is_file) kind = "blob"
            else if (resolved in is_dir) kind = "tree"
            else {
                printf "error: %s links to %s, which Git does not track.\n", page, target >"/dev/stderr"
                broken = 1
                return target
            }
            return base "/" kind "/" commit "/" resolved anchor
        }
        BEGIN {
            n = split(pages, list, "\n")
            for (i = 1; i <= n; i++) if (list[i] != "") is_page[list[i]] = 1
            n = split(files, list, "\n")
            for (i = 1; i <= n; i++) {
                if (list[i] == "") continue
                is_file[list[i]] = 1
                parent = list[i]
                while (sub(/\/[^\/]*$/, "", parent)) is_dir[parent] = 1
            }
        }
        END { exit broken }
        /^[ \t]*(```|~~~)/ { fenced = !fenced; print; next }
        fenced { print; next }
        {
            line = $0
            out = ""
            while (match(line, /`+|\]\(/)) {
                token = substr(line, RSTART, RLENGTH)
                out = out substr(line, 1, RSTART + RLENGTH - 1)
                line = substr(line, RSTART + RLENGTH)
                if (token ~ /^`/) {
                    # Inline code: copy up to the closing backticks.
                    end = index(line, token)
                    if (end) {
                        out = out substr(line, 1, end + length(token) - 1)
                        line = substr(line, end + length(token))
                    }
                } else if (match(line, /^[^) ]*/)) {
                    out = out rewrite(substr(line, 1, RLENGTH))
                    line = substr(line, RLENGTH + 1)
                }
            }
            print out line
        }
    ' "$root/$page" >"$staging/$page" || broken=1
done
if ((broken)); then
    echo "error: fix the links above, or commit the files they lead to." >&2
    exit 1
fi

mdbook build --dest-dir "$site" "$staging"
# mdBook copies every other file in the book root, its settings included.
rm "$site/book.toml"

# The workspace's crates, and the two crates the facade re-exports from other
# projects.
packages=()
while IFS= read -r package; do
    packages+=(-p "$package")
done < <(cargo metadata --manifest-path "$root/Cargo.toml" --format-version 1 --no-deps |
    jq -r '.packages[].name')
# A broken link in the API docs is a warning, and fails the build.
RUSTDOCFLAGS="-D warnings" cargo doc --manifest-path "$root/Cargo.toml" --locked --no-deps \
    "${packages[@]}" -p isomancy-setup -p isomancy-math
cp -r "$root/target/doc" "$site/api"

# Rustdoc checks its own links, and its source-line anchors only exist once
# JavaScript runs. mdBook's 404 page links to the server root.
lychee --offline --include-fragments --no-progress \
    --exclude-path '/docs-site/api/' --exclude-path '/docs-site/404\.html$' "$site"
echo "The site is in $site"
