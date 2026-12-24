fn git(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// `branch (commit)` for Settings and bug reports. A build without git just says less.
fn build_id() {
    println!("cargo:rerun-if-env-changed=RUSTIFY_COMMIT");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    // An unpacked source archive can lie inside someone else's repository.
    let ours = git(&["rev-parse", "--show-prefix"]).as_deref() == Some("crates/rustify/");
    let git = |args: &[&str]| ours.then(|| git(args)).flatten();
    // HEAD moves with a checkout, its log with every commit. In a worktree git knows where they are.
    for file in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", file]).filter(|p| std::path::Path::new(p).exists()) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    // Nix builds without a repository and passes the commit.
    let commit = std::env::var("RUSTIFY_COMMIT").ok().filter(|c| !c.is_empty()).or_else(|| git(&["rev-parse", "HEAD"]));
    let commit = commit.map(|c| format!("({})", c.chars().take(7).collect::<String>()));
    // CI checks a release tag out without a branch. The tag would only repeat the version.
    let release = ours && std::env::var("GITHUB_REF_TYPE").as_deref() == Ok("tag");
    let branch = git(&["symbolic-ref", "--short", "-q", "HEAD"]).or_else(|| release.then(|| "release".into()));
    let id: Vec<String> = branch.into_iter().chain(commit).collect();
    println!("cargo:rustc-env=RUSTIFY_BUILD={}", id.join(" "));
}

fn main() {
    build_id();
    println!("cargo:rerun-if-changed=src/connect/wire.proto");
    protobuf_codegen::Codegen::new()
        .pure()
        .include("src/connect")
        .input("src/connect/wire.proto")
        .cargo_out_dir("connect")
        .run_from_script();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
    let brand_png = std::path::Path::new(&manifest).join("../../assets/melora-brand-icon-64.png");
    println!("cargo:rerun-if-changed={}", brand_png.display());
    let png = std::fs::read(&brand_png).expect("assets/melora-brand-icon-64.png");
    let mut ico = Vec::with_capacity(png.len() + 22);
    ico.extend_from_slice(&[0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0]);
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png);
    let icon = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("melora.ico");
    std::fs::write(&icon, ico).expect("write Melora icon");

    let mut res = winresource::WindowsResource::new();
    res.set_language(0x0409);
    res.set_icon(icon.to_str().expect("icon path"));
    res.set("ProductName", "Melora");
    res.set("FileDescription", "Melora");
    res.set("OriginalFilename", "melora.exe");
    res.set("InternalName", "Melora");
    res.set("CompanyName", "Melora");
    res.set("LegalCopyright", "Copyright (c) 2026 Rustify contributors");
    res.set("Comments", "Melora - independent Spotify client");
    res.compile().expect("compile Windows resources");
}
