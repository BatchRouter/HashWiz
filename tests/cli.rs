use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

const SHA256_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const BLAKE3_ABC: &str = "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85";

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hashwiz"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn report(output: Output, code: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn sha256_matches_empty_and_multi_buffer_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("empty"), []).unwrap();
    fs::write(root.join("million"), vec![b'a'; 1_000_000]).unwrap();
    let value = report(
        run(
            root,
            &["hash", "--json", "-a", "sha256", "empty", "million"],
        ),
        0,
    );
    let files = value["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["path"], "empty");
    assert_eq!(
        files[0]["digest"],
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(files[1]["path"], "million");
    assert_eq!(
        files[1]["digest"],
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn hashes_files_and_trees_with_both_algorithms() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("tree")).unwrap();
    fs::write(root.join("tree/example.txt"), b"abc").unwrap();
    fs::write(root.join("tree/empty"), b"").unwrap();

    let result = report(
        run(
            root,
            &["--json", "hash", "tree", "tree/example.txt", "-j", "2"],
        ),
        0,
    );
    assert_eq!(result["algorithm"], "blake3");
    let files = result["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let example = files.iter().find(|file| file["size"] == 3).unwrap();
    assert_eq!(example["digest"], BLAKE3_ABC);

    let result = report(
        run(
            root,
            &["hash", "--json", "-a", "sha256", "tree/example.txt"],
        ),
        0,
    );
    assert_eq!(result["algorithm"], "sha256");
    assert_eq!(result["files"][0]["digest"], SHA256_ABC);
    assert_eq!(
        run(root, &["hash", "tree", "-j", "0"]).status.code(),
        Some(2)
    );
    assert_eq!(run(root, &["hash", "missing"]).status.code(), Some(1));
}

#[test]
fn creates_manifest_for_a_single_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("example.txt"), b"abc").unwrap();
    let result = report(
        run(
            root,
            &["create", "example.txt", "-o", "checksums.json", "--json"],
        ),
        0,
    );
    assert_eq!(result["files_written"], 1);
    let result = report(run(root, &["check", "checksums.json", "--json"]), 0);
    assert_eq!(
        result["files"],
        json!([{"path": "example.txt", "status": "ok"}])
    );
}

#[test]
fn verifies_relocated_manifest_and_reports_all_changed_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("tree/nested")).unwrap();
    fs::write(root.join("tree/nested/café file.txt"), b"abc").unwrap();
    fs::write(root.join("tree/resize"), b"abc").unwrap();
    fs::write(root.join("tree/deleted"), b"abc").unwrap();

    let args = [
        "create",
        "tree",
        "-o",
        "tree/checksums.json",
        "--json",
        "-a",
        "sha256",
    ];
    let result = report(run(root, &args), 0);
    assert_eq!(result["files_written"], 3);
    let original = fs::read(root.join("tree/checksums.json")).unwrap();
    assert_eq!(run(root, &args).status.code(), Some(1));
    assert_eq!(
        original,
        fs::read(root.join("tree/checksums.json")).unwrap()
    );
    let result = report(run(root, &["check", "tree/checksums.json", "--json"]), 0);
    assert_eq!(result["algorithm"], "sha256");
    assert_eq!(result["ok"], true);
    assert_eq!(
        run(root, &["check", "tree/checksums.json", "-a", "blake3"])
            .status
            .code(),
        Some(1)
    );

    fs::rename(root.join("tree"), root.join("relocated")).unwrap();
    fs::rename(
        root.join("relocated/checksums.json"),
        root.join("outside.json"),
    )
    .unwrap();
    fs::write(root.join("relocated/nested/café file.txt"), b"abd").unwrap();
    fs::write(root.join("relocated/resize"), b"abcd").unwrap();
    fs::remove_file(root.join("relocated/deleted")).unwrap();
    let result = report(
        run(
            root,
            &["check", "outside.json", "--root", "relocated", "--json"],
        ),
        1,
    );
    assert_eq!(result["ok"], false);
    let files = result["files"].as_array().unwrap();
    assert_eq!(files[0]["status"], "missing");
    assert_eq!(files[1]["path"], "nested/café file.txt");
    assert_eq!(files[1]["status"], "digest_mismatch");
    assert_eq!(files[2]["status"], "size_mismatch");
}

#[test]
fn two_case_variants_need_two_directory_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Docs")).unwrap();
    fs::write(root.join("Docs/Name"), "abc").unwrap();
    let record = |path: &str| json!({"path": path, "size": 3, "digest": SHA256_ABC});
    let check = |other: &str, code| {
        let manifest = json!({
            "version": 1, "algorithm": "sha256",
            "files": [record("Docs/Name"), record(other)]
        });
        fs::write(root.join("list.json"), manifest.to_string()).unwrap();
        report(run(root, &["check", "--json", "list.json"]), code)
    };
    let report = check("Docs/name", 1);
    assert_eq!(report["ok"], false);
    assert_eq!(report["files"][0]["status"], "ok");
    if root.join("Docs/name").exists() {
        assert_eq!(report["files"][1]["status"], "error");
        assert!(
            report["files"][1]["detail"]
                .as_str()
                .unwrap()
                .contains("same destination name")
        );
    } else {
        assert_eq!(report["files"][1]["status"], "missing");
        fs::hard_link(root.join("Docs/Name"), root.join("Docs/name")).unwrap();
        assert_eq!(check("Docs/name", 0)["ok"], true);
    }
    // A hard link with a separate directory entry is a valid second name.
    fs::hard_link(root.join("Docs/Name"), root.join("Docs/Other")).unwrap();
    assert_eq!(check("Docs/Other", 0)["ok"], true);
}

#[test]
fn rejects_unsafe_or_malformed_manifest_before_file_checks() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("outside"), b"abc").unwrap();
    fs::create_dir(root.join("tree")).unwrap();
    for path in [
        "../outside",
        "hello/../outside",
        "./outside",
        "/outside",
        "C:/outside",
        "C:outside",
        "dir\\outside",
        "file:stream",
        "NUL.txt",
        "folder//file",
        "trailing.",
    ] {
        let manifest = json!({
            "version": 1,
            "algorithm": "sha256",
            "files": [{"path": path, "size": 3, "digest": SHA256_ABC}]
        });
        fs::write(root.join("unsafe.json"), manifest.to_string()).unwrap();
        let output = run(root, &["check", "unsafe.json", "--root", "tree", "--json"]);
        assert_eq!(output.status.code(), Some(1), "{path}");
        assert!(output.stdout.is_empty(), "{path}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("invalid portable manifest path"),
            "{path}"
        );
    }

    let record = json!({"path": "one", "size": 3, "digest": SHA256_ABC});
    let manifest = json!({"version": 1, "algorithm": "sha256", "files": [record, record]});
    fs::write(root.join("unsafe.json"), manifest.to_string()).unwrap();
    let output = run(root, &["check", "unsafe.json", "--root", "tree", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("duplicate manifest path"));

    let manifest = json!({"version": 1, "algorithm": "sha256", "files": []});
    fs::write(root.join("unsafe.json"), manifest.to_string()).unwrap();
    let output = run(root, &["check", "unsafe.json", "--root", "tree", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("manifest lists no files"));
}

#[test]
fn manifest_errors_escape_control_characters() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let manifest = json!({"version": 1, "algorithm": "sha256", "files": [], "\u{1b}[2J\nok": 1});
    fs::write(root.join("checksums.json"), manifest.to_string()).unwrap();
    let output = run(root, &["check", "checksums.json"]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.contains("unknown field"));
    assert!(
        !message.trim_end().contains(char::is_control),
        "{message:?}"
    );
}

#[test]
fn excludes_links_from_walks_and_manifest_checks() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("tree")).unwrap();
    fs::create_dir(root.join("outside")).unwrap();
    fs::write(root.join("outside/secret"), b"abc").unwrap();

    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("outside"), root.join("tree/linked")).unwrap();
    #[cfg(windows)]
    if let Err(error) =
        std::os::windows::fs::symlink_dir(root.join("outside"), root.join("tree/linked"))
    {
        assert!(matches!(error.raw_os_error(), Some(1314)));
        // A junction tests the reparse-point boundary without developer-mode privileges.
        let output = Command::new("cmd.exe")
            .current_dir(root)
            .args(["/C", "mklink", "/J", r"tree\linked", "outside"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let results = report(run(root, &["hash", "tree", "--json"]), 0);
    assert_eq!(results["files"], json!([]));
    // A link that the user names is followed.
    let results = report(run(root, &["hash", "tree/linked/", "--json"]), 0);
    assert_eq!(results["files"].as_array().unwrap().len(), 1);
    let manifest = json!({
        "version": 1,
        "algorithm": "sha256",
        "files": [{"path": "linked/secret", "size": 3, "digest": SHA256_ABC}]
    });
    fs::write(root.join("checksums.json"), manifest.to_string()).unwrap();
    let result = report(
        run(
            root,
            &["check", "checksums.json", "--root", "tree", "--json"],
        ),
        1,
    );
    assert_eq!(result["files"][0]["status"], "error");
}

#[cfg(unix)]
#[test]
fn unreadable_folders_are_reported_and_the_rest_still_listed() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("a"), b"abc").unwrap();
    fs::write(root.join("b"), b"abc").unwrap();
    let locked = root.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads the folder anyway.
    if fs::read_dir(&locked).is_ok() {
        return;
    }
    let duplicates = run(root, &["duplicates", ".", "--json"]);
    let hash = run(root, &["hash", "."]);
    let create = run(root, &["create", ".", "-o", "checksums.json"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();

    let result = report(duplicates, 1);
    assert_eq!(result["groups"][0]["paths"].as_array().unwrap().len(), 2);
    assert!(
        result["skipped"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("locked")
    );
    assert_eq!(hash.status.code(), Some(1));
    assert_eq!(String::from_utf8(hash.stdout).unwrap().lines().count(), 2);
    assert!(String::from_utf8_lossy(&hash.stderr).contains("Results are incomplete"));
    assert_eq!(create.status.code(), Some(1));
    assert!(!root.join("checksums.json").exists());
}

#[cfg(unix)]
#[test]
fn new_manifests_get_the_usual_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("example.txt"), b"abc").unwrap();
    let args = ["create", "example.txt", "-o", "checksums.json"];
    assert!(run(root, &args).status.success());
    let mode = |name| fs::metadata(root.join(name)).unwrap().permissions().mode();
    assert_eq!(mode("checksums.json"), mode("example.txt"));
}

#[cfg(unix)]
#[test]
fn follows_a_linked_manifest_folder_and_linked_arguments() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("real")).unwrap();
    fs::write(root.join("real/example.txt"), b"abc").unwrap();
    symlink("real", root.join("linked")).unwrap();
    symlink("real/example.txt", root.join("file-link")).unwrap();
    let args = ["create", "linked", "-o", "linked/checksums.json", "--json"];
    assert_eq!(report(run(root, &args), 0)["files_written"], 1);
    report(run(root, &["check", "linked/checksums.json", "--json"]), 0);
    let result = report(run(root, &["hash", "file-link", "--json"]), 0);
    assert_eq!(result["files"][0]["digest"], BLAKE3_ABC);
}

#[cfg(unix)]
#[test]
fn create_lists_every_unportable_name_before_reading_files() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("tree")).unwrap();
    for name in ["a-locked", "b 12:00.log", "what?.txt"] {
        fs::write(root.join("tree").join(name), b"abc").unwrap();
    }
    // Reading this first would fail with a permission error instead.
    let locked = root.join("tree/a-locked");
    fs::set_permissions(locked, fs::Permissions::from_mode(0o000)).unwrap();
    let output = run(root, &["create", "tree", "-o", "checksums.json", "-j", "1"]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("b 12:00.log") && message.contains("what?.txt"),
        "{message}"
    );
}

#[test]
fn finds_separate_identical_files_without_counting_hardlinks() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("a"), b"abc").unwrap();
    fs::hard_link(root.join("a"), root.join("a-alias")).unwrap();
    fs::write(root.join("b"), b"abc").unwrap();
    fs::write(root.join("c"), b"abd").unwrap();
    fs::write(root.join("other-size"), b"zz").unwrap();
    let result = report(run(root, &["duplicates", ".", "--json", "-j", "3"]), 0);
    assert_eq!(result["files_scanned"], 5);
    assert_eq!(result["reclaimable_bytes"], 3);
    let groups = result["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["size"], 3);
    let paths = groups[0]["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    assert!(
        paths
            .iter()
            .any(|path| Path::new(path.as_str().unwrap()).ends_with("a"))
    );
    assert!(
        paths
            .iter()
            .any(|path| Path::new(path.as_str().unwrap()).ends_with("b"))
    );
    assert_eq!(fs::read(root.join("a-alias")).unwrap(), b"abc");
    assert_eq!(fs::read(root.join("b")).unwrap(), b"abc");
}

#[test]
fn command_names_produce_identical_json_and_keep_no_args_in_terminal() {
    use std::io::Write;
    use std::process::Stdio;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("example.txt"), b"abc").unwrap();
    let args = ["hash", "example.txt", "--json"];
    let result = Command::new(env!("CARGO_BIN_EXE_hwz"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, run(root, &args).stdout);

    for exe in [env!("CARGO_BIN_EXE_hwz"), env!("CARGO_BIN_EXE_hashwiz")] {
        let mut child = Command::new(exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(b"example.txt\n");
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Usage:"));
    }
}
