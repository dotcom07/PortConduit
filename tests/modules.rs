use portconduit::manifest::{discover_modules, parse_manifest};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const TEMPLATE: &str = include_str!("../docs/module-template/module.toml");

#[test]
fn catalog_modules_have_matching_ids_and_documentation() {
    let root = Path::new("modules");
    let catalog = fs::read_to_string(root.join("README.md")).unwrap();
    let modules = discover_modules(Some(root)).unwrap();
    for entry in fs::read_dir(root).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        assert!(
            dir.join("module.toml").is_file(),
            "Missing manifest in {}",
            dir.display()
        );
        let m = modules
            .iter()
            .find(|m| dir == root.join(&m.id))
            .unwrap_or_else(|| panic!("Mismatched module id in {}", dir.display()));
        assert!(
            dir.join("README.md").is_file(),
            "Missing README for {}",
            m.id
        );
        assert!(
            catalog.contains(&format!("]({}/README.md)", m.id)),
            "Missing catalog link for {}",
            m.id
        );
    }
}

#[test]
fn reject_mistyped_fields_and_paths_outside_the_module() {
    for (from, to) in [
        ("example-viewer", ".."),
        ("example-viewer", "../other"),
        ("copy-exe", "unknown-kind"),
        ("filename =", "unexpected = true\nfilename ="),
        ("ExampleViewer.exe", "../other.exe"),
        ("drive_c/Example Viewer", "/tmp"),
        ("drive_c/Example Viewer", "drive_c/../../outside"),
        ("# [[patches]]", "[[patch]]"),
    ] {
        assert!(
            parse_manifest(&TEMPLATE.replace(from, to)).is_err(),
            "accepted {to}"
        );
    }
    for patch in [
        "kind = 'nsis-extract'\nsource = 'drive_c/file'\ntarget_dir = 'sys32'\nfiles = ['../outside']",
        "kind = 'vc6-mfc42'\nurl = 'https://example.org/'\ntarget_dir = '../outside'",
        "kind = 'dll-override'\ndll = 'example'\nmode = 'builtin'\nmisspelled = true",
    ] {
        assert!(parse_manifest(&format!("{TEMPLATE}\n[[patches]]\n{patch}")).is_err());
    }
    assert!(parse_manifest(&TEMPLATE.replace("Example Viewer", "문서 보기")).is_ok());
}

// Exercise the real CLI in a disposable checkout. The fake Wine only records
// registry imports so CI never launches an app or downloads an installer.
#[test]
fn module_installs_isolate_patches_and_preserve_existing_prefixes() {
    let tmp = std::env::temp_dir().join(format!("portconduit-test-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let cli = tmp.join("portconduit");
    fs::copy(env!("CARGO_BIN_EXE_portconduit"), &cli).unwrap();
    fs::copy("Cargo.toml", tmp.join("Cargo.toml")).unwrap();
    let wine = tmp.join("wine");
    fs::write(
        &wine,
        r#"#!/bin/sh
case "$1" in
  wineboot) mkdir -p "$WINEPREFIX/drive_c" ;;
  regedit) cat "$2" >> "$WINEPREFIX/imports" ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&wine, fs::Permissions::from_mode(0o700)).unwrap();
    let run = |args: &[&str]| {
        Command::new(&cli)
            .current_dir(&tmp)
            .env("PORTCONDUIT_STATE_DIR", &tmp)
            .env("PORTCONDUIT_WINE_BIN", &wine)
            .args(args)
            .output()
            .unwrap()
    };
    let add = |dir: &str, raw: &str| {
        let path = tmp.join("modules").join(dir);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("module.toml"), raw).unwrap();
    };
    let file = "ExampleViewer.exe";
    fs::write(tmp.join(file), "placeholder").unwrap();
    add("example-viewer", TEMPLATE);
    assert!(run(&["install", file]).status.success());
    let original = tmp.join("prefixes/example-viewer");
    let marker = original.join("keep");
    fs::write(&marker, "existing data").unwrap();
    assert!(!run(&["install", file]).status.success());
    assert!(
        !run(&["install", file, "--module", "example-viewer"])
            .status
            .success()
    );
    assert!(marker.exists());

    let patched = TEMPLATE
        .replace("example-viewer", "other-viewer")
        .replace("ExampleViewer.exe", "exampleviewer.exe");
    add(
        "other-viewer",
        &format!(
            r#"{patched}
[[patches]]
kind = "dll-override"
dll = "example"
mode = "builtin"

[[patches]]
kind = "reg-keys"
key = 'HKEY_CURRENT_USER\Software\Example'
values = {{ Mode = "test" }}
"#
        ),
    );
    let result = run(&["install", file]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Multiple modules"));
    let other = tmp.join("prefixes/other-viewer");
    assert!(!other.exists());
    assert!(
        run(&["install", file, "--module", "other-viewer"])
            .status
            .success()
    );
    let imports = fs::read_to_string(other.join("imports")).unwrap();
    assert!(imports.find("DllOverrides").unwrap() < imports.find("Software\\Example").unwrap());
    assert!(!original.join("imports").exists());
    assert!(marker.exists());

    add("duplicate", TEMPLATE);
    assert!(!run(&["modules", "list"]).status.success());
    fs::remove_dir_all(tmp).unwrap();
}
