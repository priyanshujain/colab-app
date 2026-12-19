---
name: release
description: Cut a signed, notarized GitHub release of Colab Notebook. Use when asked to release, publish, or ship a new version.
---

Only bump the patch number: 0.1.1 becomes 0.1.2. Never touch major or minor unless told.

1. Working tree must be clean apart from untracked junk. `just test` must pass.
2. If the look of the app changed since the last tag (`git diff vPREV --stat -- ui/src`), run `.claude/skills/release/screenshots.sh`. It renders the UI headlessly against the mock API and rewrites `.github/screenshot.png`, `.github/agent.png`, `docs/src/images/screenshot.png`, `docs/src/images/settings.png` and `docs/src/images/themes.png`. Read every PNG and check for clipped text, wrong chrome or blur before you commit. Commit only those PNGs as `update screenshots`.
3. Bump `version` in the root `Cargo.toml` (`[workspace.package]`). `ui/package.json` stays as is.
4. Run `.claude/skills/release/release.sh`. It builds the app, signs it with the Developer ID identity, notarizes the app and a DMG using the API key in `~/.margin-signing`, staples, and checks both with `spctl`. Both must say `source=Notarized Developer ID`. It takes a few minutes, so use a 10 minute timeout.
5. Commit `Cargo.toml` and `Cargo.lock` as `release X.Y.Z`, push, then `git tag vX.Y.Z` and push the tag.
6. `gh release create vX.Y.Z target/release/bundle/dmg/Colab-Notebook-X.Y.Z-aarch64.dmg --title X.Y.Z --notes "..."`. Notes are a casual plain-text line or two about what changed since the last tag (`git log vPREV..HEAD --oneline`). No markdown.
7. Pin the Nix package to the release: `jq -n --arg v X.Y.Z --arg h "$(nix store prefetch-file --json <dmg url> | jq -r .hash)" '{version: $v, hash: $h}' > nix/release.json`, check `nix build .#colab-notebook`, and commit `nix/release.json` as `point the nix package at vX.Y.Z`.
8. Publishing the release starts the release-server workflow. It builds the Linux server, attaches it to the release and commits `nix/server.json`. Wait for it to finish and pull.
9. Once the release is up with the DMG attached, run `cargo clean` so the build does not leave tens of GB in `target/`. It deletes the DMG too, so only do it after step 6 succeeds.

Tauri's own DMG bundler fails on current macOS because `hdiutil` prints a deprecation warning, so the script builds only `--bundles app` and makes the DMG with `hdiutil` directly. Do not switch back to `--bundles dmg`.
