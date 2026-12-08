# Documentation site design

**Status:** Approved · **Date:** 2026-12-08

## Why

The engine's docs should help people understand the engine directly. Someone
writing a game should be able to look up the API quickly and find instructions
for using the engine. GitHub Pages ran the Markdown through Jekyll from
`master`. An unclosed `{{` broke that build after the merge, because the build
never ran on the pull request.

## Goals

- One site with the prose docs and the API reference, searchable, with a
  sidebar.
- Every pull request builds the site, and a broken build or link fails the
  check. Only `master` deploys.
- The Markdown stays where it is, and stays readable on GitHub.

## Non-goals

- New content. A "your first game" guide is a separate branch, after the demo
  moves out of the engine (setup plan, Task 10).
- Versioned docs per release.
- GitHub's built-in Wiki, which would be a second copy of the docs.

## Approaches

1. **mdBook for the prose, rustdoc for the API.** Chosen. Rust tooling, a
   single binary, and the docs stay in place. It needs a `SUMMARY.md` for the
   sidebar, and links to source files are rewritten when the site is built.
2. **Everything in rustdoc**, with the Markdown included in a `docs` module.
   Rejected: rustdoc does not resolve links between `.md` files, and the prose
   would become part of the API crate.
3. **MkDocs Material.** Rejected: it adds Python tooling to a Rust-only
   repository, and needs the same link rewriting.

## Design

- **Sidebar:** `docs/SUMMARY.md` lists the pages in this order: Introduction
  (`README.md`), Architecture, the crate charters, Conventions, the PRD, and a
  link to the API reference. Its links work on GitHub too. The specs and plans
  in `docs/superpowers/` are not pages.
- **Build script:** `scripts/docs-site.sh` builds the whole site into
  `target/docs-site/`, so it is already ignored. It copies the pages into a
  staging directory with the same layout as the repository, so their relative
  links keep working. A link to a file that is not a page (source, config, specs
  and plans) becomes a link to that file on GitHub, at the commit being built.
  Then it runs `mdbook build`, and `cargo doc --no-deps` for the workspace and
  for `isomancy-setup` and `isomancy-math`, so the facade's re-exports have
  pages. The API goes under `/api/`.
- **Link check:** after the build, all links inside the site must resolve. Links
  to other sites are not checked, so the check does not depend on the network.
- **Workflow:** `.github/workflows/docs.yml` runs the script on every pull
  request and on pushes to `master`. Only a push to `master` deploys, with
  `actions/upload-pages-artifact` and `actions/deploy-pages`. The tool versions
  are pinned in the workflow.
- **Required check:** the author adds the build job to the branch protection
  rule for `master`, because Claude's account has no admin rights.
- **Docs:** the README's "Build and test" section says how to build the site
  locally. AGENTS.md says to add a new doc to `SUMMARY.md`.

## Left to the builder

- The script's link rewriting. Bash, like `setup.sh`, unless that becomes
  fragile.
- The link checker, as long as it is pinned and works offline.
- How `/` and `/api/` link to each other.
