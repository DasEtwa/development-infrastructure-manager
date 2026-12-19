use super::*;
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
};
use sysinfo::{Disks, System};
static RUN: Mutex<()> = Mutex::new(());
static PROGRESS: Mutex<f64> = Mutex::new(0.);
fn guard(p: &Path) -> Result<()> {
    ensure!(p.is_absolute() && p.is_dir());
    for a in p.ancestors() {
        normal(a)?
    }
    Ok(())
}
fn normal(p: &Path) -> Result<()> {
    let m = p.symlink_metadata()?;
    ensure!(!m.is_symlink());
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(m.file_attributes() & 1024 == 0);
    }
    Ok(())
}
fn scan(p: &Path) -> Result<()> {
    for e in p.read_dir()? {
        let e = e?;
        normal(&e.path())?;
        if e.file_type()?.is_dir() {
            scan(&e.path())?
        }
    }
    Ok(())
}
fn isolated(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "PATHEXT",
        "TEMP",
        "TMP",
        "TMPDIR",
        "HOME",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "LANG",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.stdin(Stdio::null());
    cmd
}
fn git(p: &Path, args: &[&str]) -> Option<String> {
    let o = isolated("git")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=",
            "-C",
        ])
        .arg(p)
        .args(args)
        .output()
        .ok()?;
    o.status.success().then(|| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .take(50)
            .collect::<Vec<_>>()
            .join("\n")
    })
}
pub fn serve(c: &V, op: &str, a: &V) -> Result<V> {
    if op == "status" {
        let mut s = System::new();
        s.refresh_cpu_usage();
        thread::sleep(Duration::from_millis(250));
        s.refresh_cpu_usage();
        s.refresh_memory();
        let disks=Disks::new_with_refreshed_list().iter().map(|d|json!({"mount":d.mount_point(),"free":d.available_space(),"total":d.total_space()})).collect::<Vec<_>>();
        return Ok(
            json!({"os":System::long_os_version(),"cpu":s.global_cpu_usage(),"ram":s.used_memory(),"total":s.total_memory(),"disks":disks,"folders":c["folders"],"stores":c["stores"],"progress":*PROGRESS.lock().unwrap()}),
        );
    }
    let id = key(a, "project")?;
    let p = Path::new(st(&c["folders"], id)?);
    guard(p)?;
    if op == "git" {
        ensure!(c["trusted_git"][id] == true && p.join(".git").is_dir());
        scan(p)?;
        return Ok(
            json!({"status":git(p,&["status","--short","--branch","--ignore-submodules=all"]),"branches":git(p,&["branch","--list"]),"commits":git(p,&["log","-10","--format=%h %cs %s"]),"tags":git(p,&["tag","--sort=-creatordate"]),"lfs":git(p,&["lfs","ls-files"])}),
        );
    }
    let _lock = RUN.try_lock().map_err(|_| anyhow!("busy"))?;
    let route = &c["routes"][key(a, "target")?][id];
    let addr = address(st(route, "addr")?)?;
    let auth = secret(st(route, "auth")?)?;
    ensure!(auth.bytes().all(|b| b.is_ascii_alphanumeric()));
    let mut cmd = isolated("restic");
    if let Some(cache) = std::env::var_os("RESTIC_CACHE_DIR") {
        cmd.env("RESTIC_CACHE_DIR", cache);
    }
    cmd.current_dir(p)
        .env(
            "RESTIC_REPOSITORY",
            format!("rest:http://dim:{auth}@{addr}/{id}/"),
        )
        .env("RESTIC_PASSWORD", secret(st(route, "password")?)?)
        .env("RESTIC_PROGRESS_FPS", "1")
        .args(["--json", "--retry-lock", "5s"])
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    let mut requested = None;
    match op {
        "start_backup" => {
            scan(p)?;
            cmd.args(["backup", "--compression", "auto"]);
            #[cfg(unix)]
            cmd.arg("--one-file-system");
            for x in ["node_modules", "target", "__pycache__", ".cache", "*.tmp"]
                .into_iter()
                .chain(
                    c["exclude"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(V::as_str),
                )
            {
                cmd.arg("--exclude").arg(x);
            }
            cmd.arg(".");
        }
        "verify_backup" => {
            cmd.args(["check", "--read-data"]);
        }
        "list_snapshots" => {
            cmd.arg("snapshots");
        }
        "init" => {
            cmd.args(["init", "--repository-version", "2"]);
        }
        "retention" => {
            let n = a["keep"].as_u64().context("keep")?;
            ensure!(n > 0);
            cmd.args(["forget", "--keep-last", &n.to_string(), "--dry-run"]);
        }
        "restore" => {
            let snap = st(a, "snapshot")?;
            ensure!(snap.len() == 64 && snap.bytes().all(|b| b.is_ascii_hexdigit()));
            let base = Path::new(st(c, "restore")?);
            guard(base)?;
            let dest = base.join(format!(
                "restore-{}",
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
            ));
            for folder in c["folders"].as_object().context("folders")?.values() {
                let source = Path::new(folder.as_str().context("source")?).canonicalize()?;
                ensure!(!base.canonicalize()?.starts_with(source));
            }
            cmd.args([
                "restore",
                snap,
                "--verify",
                "--overwrite",
                "never",
                "--target",
            ])
            .arg(&dest);
            if let Some(f) = a["file"].as_str().filter(|x| !x.is_empty()) {
                ensure!(
                    f.starts_with('/')
                        && f.split('/').skip(1).all(|part| !part.is_empty()
                            && part != "."
                            && part != ".."
                            && !part.contains(['\\', ':', '*', '?', '[', ']', '\0']))
                );
                requested = Some(dest.join(&f[1..]));
                cmd.args(["--include", f]);
            }
            std::fs::create_dir(&dest)?;
        }
        _ => bail!("operation"),
    }
    if matches!(op, "list_snapshots" | "retention") {
        let out = cmd.output()?;
        ensure!(out.status.success());
        return Ok(serde_json::from_slice(&out.stdout)?);
    }
    *PROGRESS.lock().unwrap() = 0.;
    let mut child = cmd.stdout(Stdio::piped()).spawn()?;
    let err = child.stderr.take().unwrap();
    let errors = thread::spawn(move || {
        BufReader::new(err)
            .lines()
            .map_while(Result::ok)
            .fold(false, |acc, l| {
                acc || l.contains("no space left")
                    || l.contains("disk full")
                    || l.contains("507 Insufficient")
            })
    });
    let mut result = json!({});
    let mut space = false;
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        space |= line.contains("no space left") || line.contains("disk full");
        if let Ok(v) = serde_json::from_str::<V>(&line) {
            if let Some(n) = v["percent_done"].as_f64() {
                *PROGRESS.lock().unwrap() = n
            }
            if v["message_type"] == "summary" {
                result = json!({"snapshot":v["snapshot_id"],"bytes":v["data_added"],"files":v["total_files_processed"]})
            }
        }
    }
    let success = child.wait()?.success()
        && requested.is_none_or(|file: std::path::PathBuf| {
            file.parent().is_some_and(|p| guard(p).is_ok())
                && normal(&file).is_ok()
                && file.is_file()
        });
    space |= errors.join().unwrap_or(false);
    *PROGRESS.lock().unwrap() = 0.;
    Ok(json!({"ok":success,"summary":result,"space":space}))
}
