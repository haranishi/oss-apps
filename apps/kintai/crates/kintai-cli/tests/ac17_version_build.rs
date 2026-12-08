//! AC-17.1: exercise Cargo's real metadata invalidation with tiny dependency-free crates.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// `self.0` is the fixture root; the Cargo workspace is `self.1` below it (empty: the root).
struct Fixture(PathBuf, &'static str);

impl Fixture {
    fn new() -> Self {
        Self::with_workspace_at("")
    }

    /// The workspace sits `workspace` below the fixture root, like `apps/<name>/`
    /// in a repository that holds several applications.
    fn with_workspace_at(workspace: &'static str) -> Self {
        // build.rs searches every ancestor for `.git`, so the fixture must live
        // outside any checkout (Cargo's target directory is usually inside one).
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("kintai-version-build-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let outer = root.ancestors().find(|dir| dir.join(".git").exists());
        assert!(
            outer.is_none(),
            "the temporary directory is inside a Git checkout: {}",
            outer.map_or_else(String::new, |dir| dir.display().to_string())
        );
        let fixture = Self(root, workspace);
        let ws = fixture.workspace();
        fs::create_dir_all(ws.join("crates/cli/src")).unwrap();
        fs::write(
            ws.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/cli\"]\nresolver = \"2\"\n",
        )
        .unwrap();
        fs::write(
            ws.join("crates/cli/Cargo.toml"),
            "[package]\nname = \"revision-fixture\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(ws.join("crates/cli/build.rs"), include_str!("../build.rs")).unwrap();
        fs::write(
            ws.join("crates/cli/src/main.rs"),
            "fn main() { println!(\"{}\", env!(\"KINTAI_GIT_HASH\")); }\n",
        )
        .unwrap();
        fixture
    }

    fn workspace(&self) -> PathBuf {
        if self.1.is_empty() {
            self.0.clone()
        } else {
            self.0.join(self.1)
        }
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, name: &str, contents: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn revision(&self, override_hash: Option<&str>) -> String {
        let mut command = Command::new(env!("CARGO"));
        command
            .args(["run", "--quiet", "--offline"])
            .current_dir(self.workspace())
            .env("CARGO_TARGET_DIR", self.workspace().join("target"))
            .env_remove("KINTAI_GIT_HASH");
        if let Some(hash) = override_hash {
            command.env("KINTAI_GIT_HASH", hash);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn ac17_1_archive_to_checkout_and_packed_to_loose_refresh_the_revision() {
    let fixture = Fixture::new();
    assert_eq!(fixture.revision(None), "unknown");
    fixture.write(".git/HEAD", "ref: refs/heads/main\n");
    fixture.write(
        ".git/refs/heads/main",
        "aaaaaaa1111111111111111111111111111111111\n",
    );
    assert_eq!(fixture.revision(None), "aaaaaaa");
    fixture.write(
        ".git/packed-refs",
        "bbbbbbb2222222222222222222222222222222222 refs/heads/main\n",
    );
    fs::remove_file(fixture.path().join(".git/refs/heads/main")).unwrap();
    assert_eq!(fixture.revision(None), "bbbbbbb");
    fixture.write(
        ".git/refs/heads/main",
        "ccccccc3333333333333333333333333333333333\n",
    );
    assert_eq!(fixture.revision(None), "ccccccc");
}

#[test]
fn ac17_1_worktree_common_refs_detached_head_and_override_are_supported() {
    let fixture = Fixture::new();
    fixture.write(".git", "gitdir: metadata/worktree\n");
    fixture.write("metadata/worktree/HEAD", "ref: refs/heads/main\n");
    fixture.write("metadata/worktree/commondir", "../common\n");
    fixture.write(
        "metadata/common/packed-refs",
        "ddddddd4444444444444444444444444444444444 refs/heads/main\n",
    );
    fs::create_dir_all(fixture.path().join("metadata/common/refs/heads")).unwrap();
    assert_eq!(fixture.revision(None), "ddddddd");
    fixture.write(
        "metadata/common/refs/heads/main",
        "eeeeeee5555555555555555555555555555555555\n",
    );
    assert_eq!(fixture.revision(None), "eeeeeee");
    fixture.write(
        "metadata/worktree/HEAD",
        "fffffff6666666666666666666666666666666666\n",
    );
    assert_eq!(fixture.revision(None), "fffffff");
    assert_eq!(fixture.revision(Some(" 123456789abcdef ")), "1234567");
    assert_eq!(fixture.revision(Some("not-a-hash")), "fffffff");
}

#[test]
fn ac17_1_git_metadata_above_the_workspace_is_found() {
    let fixture = Fixture::with_workspace_at("apps/app");
    assert_eq!(fixture.revision(None), "unknown");
    fixture.write(".git/HEAD", "ref: refs/heads/main\n");
    fixture.write(
        ".git/refs/heads/main",
        "1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n",
    );
    assert_eq!(fixture.revision(None), "1111111");
    // A worktree pointer above the workspace is resolved from its own folder.
    fs::rename(fixture.path().join(".git"), fixture.path().join("metadata")).unwrap();
    fixture.write(".git", "gitdir: metadata\n");
    fixture.write(
        "metadata/refs/heads/main",
        "2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n",
    );
    assert_eq!(fixture.revision(None), "2222222");

    // The nearest `.git` wins over one further up.
    let fixture = Fixture::with_workspace_at("apps/app");
    fixture.write(".git/HEAD", "1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n");
    fixture.write("apps/.git", "gitdir: ../nearer\n");
    fixture.write(
        "nearer/HEAD",
        "3333333ccccccccccccccccccccccccccccccccccc\n",
    );
    assert_eq!(fixture.revision(None), "3333333");
}
