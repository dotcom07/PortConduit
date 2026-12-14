# Help a Windows app run on macOS

## Report or retest

Search [existing issues](https://github.com/dotcom07/PortConduit/issues) for the
app and version. Add a result there or [open a compatibility report](https://github.com/dotcom07/PortConduit/issues/new?template=compatibility.yml).
You can help without building PortConduit or writing code.

Describe one repeatable task with public sample data. Give your macOS version,
CPU, Wine version, PortConduit revision and app build. Separate what you saw
from what you think caused it. For example, a viewer can open a window yet
produce an empty PDF. Record opening the file and printing as separate results.

Never post installers, personal documents, account details, certificate links,
tokens, local paths, screenshots with private data or raw logs. Summarize the
first relevant error after redaction. Keep private files under ignored `local/`.

## Compare a patch

1. Read the [module catalog](modules/README.md). For a new app, start with the
   [authoring guide](modules/README.md#adding-a-new-module). For an existing
   app, reproduce the reported failure with the current module first.
2. Review the manifest, download sources and changes before running anything.
   A Wine prefix is not a sandbox. Use a trusted installer and disposable data.
3. Use the [CLI setup guide](docs/getting-started.md#command-line). From the
   repository root, substitute the module ID and installer path below.
   **Setup deletes the selected prefix before installing.** Keep the fresh
   directory creation and setup together. Never point it at a working container.

   ```sh
   mkdir -p local &&
     trial="$(mktemp -d "$PWD/local/trial.XXXXXXXX")" &&
     cargo run -- setup my-viewer "$HOME/Downloads/MyViewer.exe" --interactive --prefix "$trial/prefix"
   ```

4. Run the installed executable using its actual path in that same prefix.

   ```sh
   cargo run -- run "$trial/prefix/drive_c/My Viewer/MyViewer.exe" --prefix "$trial/prefix"
   ```

5. Change one setting or patch and repeat steps 3 and 4 with a fresh directory.
   Keep the build, sample and task constant. For a browser test, ensure the
   host targets the trial prefix. A normal browser session may still use the
   default installation. Record untested steps explicitly.

If you use an AI assistant, give it only a sanitized reproduction. Ask it to
trace the failing step, suggest one change and explain how to test it. Review
the diff yourself and label any inference that still needs a manual check.

## Submit and review

- Link the issue and submit one focused pull request. Include the module README,
  manifest and [catalog entry](modules/README.md) for a new app. Include a
  synthetic test for shared runtime changes.
- Run `cargo fmt --all -- --check` and `cargo test --all-targets`.
  [CI](.github/workflows/ci.yml) runs the [catalog and installer tests](tests/modules.rs)
  on pull requests. These check metadata, module selection and patch isolation
  with a fake Wine executable. They cannot establish real app compatibility.
- Reviewers can repeat the same task on another Mac and post their environment,
  outcome and any remaining failure. Keep the claim limited to tested versions
  and tasks. Add the result to the module README so the next contributor can
  build on it.
