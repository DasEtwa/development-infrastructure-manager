use super::*;
use rusqlite::{Connection, params};
fn db() -> Result<Connection> {
    Ok(Connection::open("dim.sqlite")?)
}
pub fn setup() -> Result<()> {
    db()?.execute_batch("pragma journal_mode=WAL;
 create table if not exists config(id text primary key,data text);
 create table if not exists seen(id text primary key,t integer);
 create table if not exists audit(num integer primary key,t integer,actor text,op text,id text,state text,detail text);
 update audit set state='interrupted' where state='running';")?;
    Ok(())
}
fn config() -> Result<V> {
    let conn = db()?;
    let mut q = conn.prepare("select id,data from config order by id")?;
    let mut out = json!({});
    for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (k, v) = row?;
        out[k] = serde_json::from_str(&v)?
    }
    Ok(out)
}
fn call(c: &V, id: &str, op: &str, a: &V) -> Result<V> {
    let node = &c["nodes"][id];
    let v = post(
        st(node, "addr")?,
        &secret(st(node, "token")?)?,
        op,
        a,
        if op == "status" { 4 } else { 86400 },
    )?;
    db()?.execute(
        "insert or replace into seen values(?,?)",
        params![id, now()],
    )?;
    Ok(v)
}
fn status(c: &V, id: &str) -> V {
    let mut v = call(c, id, "status", &V::Null).unwrap_or(json!({}));
    v["online"] = json!(v["os"].is_string() || v["cpu"].is_number());
    v["seen"] = json!(db().ok().and_then(|d| {
        d.query_row("select t from seen where id=?", [id], |r| {
            r.get::<_, i64>(0)
        })
        .ok()
    }));
    v
}
fn github(path: &str, filter: &str) -> Result<V> {
    let o = std::process::Command::new("gh")
        .args(["api", "--hostname", "github.com", path, "--jq", filter])
        .output()?;
    ensure!(o.status.success());
    Ok(serde_json::from_slice(&o.stdout)?)
}
fn repo(x: &str) -> bool {
    x.split('/').count() == 2 && x.split('/').all(valid)
}
pub fn serve(c: &V, role: &str, op: &str, a: &V) -> Result<V> {
    let d = db()?;
    match op {
        "list_computers" => {
            let mut v = json!({});
            for id in c["nodes"].as_object().context("nodes")?.keys() {
                v[id] = status(c, id)
            }
            return Ok(v);
        }
        "get_computer_status" | "get_storage_usage" => return Ok(status(c, key(a, "id")?)),
        "list_projects" | "list_backup_jobs" => return config(),
        "list_repositories" => {
            let page = a["page"].as_u64().unwrap_or(1);
            return github(
                &format!("user/repos?per_page=100&page={page}&sort=pushed"),
                "[.[] | {full_name,private,pushed_at,default_branch}]",
            );
        }
        "get_repository_status" => {
            let r = st(a, "repo")?;
            ensure!(repo(r));
            let mut v = github(
                &format!("repos/{r}"),
                "{full_name,private,pushed_at,default_branch,archived}",
            )?;
            for (path, f) in [
                ("branches", "[.[].name]"),
                ("tags", "[.[].name]"),
                ("commits", "[.[]|{sha, message:.commit.message}]"),
            ] {
                v[path] = github(&format!("repos/{r}/{path}?per_page=30"), f).unwrap_or(V::Null)
            }
            return Ok(v);
        }
        "activity" | "get_backup_status" => {
            let mut q=d.prepare("select num,t,actor,op,id,state,detail from audit where (?='' or id=?1) order by num desc limit 100")?;
            let rows=q.query_map([a["id"].as_str().unwrap_or("")],|r|Ok(json!({"run":r.get::<_,i64>(0)?,"time":r.get::<_,i64>(1)?,"actor":r.get::<_,String>(2)?,"op":r.get::<_,String>(3)?,"id":r.get::<_,String>(4)?,"state":r.get::<_,String>(5)?,"detail":r.get::<_,Option<String>>(6)?})))?;
            return Ok(json!(rows.collect::<rusqlite::Result<Vec<_>>>()?));
        }
        _ => {}
    }
    let id = key(a, "id")?;
    if op == "save" {
        ensure!(role == "admin" && a["confirm"] == true);
        let src = key(a, "source")?;
        let dst = key(a, "target")?;
        let p = key(a, "project")?;
        let r = st(a, "repo")?;
        ensure!(r.is_empty() || repo(r));
        let hours = a["hours"].as_u64().context("hours")?;
        let keep = a["keep"].as_u64().context("keep")?;
        ensure!(hours <= 8760 && keep > 0 && keep <= 10000 && src != dst);
        ensure!(
            status(c, src)["folders"][p].is_string() && status(c, dst)["stores"][p].is_string()
        );
        let reserve = a["reserve"].as_u64().unwrap_or(256);
        ensure!(reserve <= 1_000_000_000);
        let j = json!({"source":src,"project":p,"target":dst,"repo":r,"hours":hours,"keep":keep,"reserve":reserve});
        let tx = d.unchecked_transaction()?;
        tx.execute(
            "insert into audit(t,actor,op,id,state,detail) values(?,?,?,?,'ok',?)",
            params![now(), role, op, id, j.to_string()],
        )?;
        tx.execute(
            "insert or replace into config values(?,?)",
            params![id, j.to_string()],
        )?;
        tx.commit()?;
        return Ok(j);
    }
    let mut j = config()?[id].clone();
    let src = key(&j, "source")?.to_owned();
    match op {
        "get_project_status" => return call(c, &src, "git", &j),
        "list_snapshots" | "retention" => return call(c, &src, op, &j),
        "start_backup" | "verify_backup" => {
            ensure!(matches!(role, "operator" | "admin" | "scheduler"))
        }
        "restore" | "init" => {
            ensure!(role == "admin" && a["confirm"] == true);
            j["snapshot"] = a["snapshot"].clone();
            j["file"] = a["file"].clone();
        }
        _ => bail!("op"),
    }
    ensure!(d.execute("insert into audit(t,actor,op,id,state) select ?,?,?,?,'running' where not exists(select 1 from audit where id=? and state='running')",params![now(),role,op,id,id])?==1);
    let run = d.last_insert_rowid();
    let c = c.clone();
    let op = op.to_string();
    thread::spawn(move || {
        let mut state = "offline";
        let mut detail = String::new();
        let preflight = if op == "start_backup" {
            available(&c, &j)
        } else {
            Ok(true)
        };
        if matches!(preflight, Ok(false)) {
            state = "space"
        } else if let Ok(v) = preflight.and_then(|_| call(&c, &src, &op, &j)) {
            state = if v["ok"] == true {
                "ok"
            } else if v["space"] == true {
                "space"
            } else {
                "failed"
            };
            detail = v["summary"].to_string();
        }
        let _ = d.execute(
            "update audit set state=?,detail=? where num=?",
            params![state, detail, run],
        );
    });
    Ok(json!({"run":run}))
}
fn available(c: &V, j: &V) -> Result<bool> {
    let v = call(c, key(j, "target")?, "status", &V::Null)?;
    let path = st(&v["stores"], key(j, "project")?)?;
    let windows = path.as_bytes().get(1) == Some(&b':');
    let normalize = |s: &str| {
        if windows {
            s.replace('\\', "/").to_lowercase()
        } else {
            s.to_string()
        }
    };
    let path = normalize(path);
    let disk = v["disks"]
        .as_array()
        .context("disks")?
        .iter()
        .filter_map(|d| {
            let mount = normalize(d["mount"].as_str()?);
            std::path::Path::new(&path)
                .starts_with(&mount)
                .then_some((mount.len(), d["free"].as_u64()?))
        })
        .max()
        .context("volume")?;
    Ok(disk.1 > j["reserve"].as_u64().unwrap_or(256) * 1048576)
}
pub fn schedule(c: V) {
    loop {
        thread::sleep(Duration::from_secs(30));
        if let (Ok(d), Ok(v)) = (db(), config()) {
            for (id, j) in v.as_object().unwrap() {
                let h = j["hours"].as_i64().unwrap_or(0);
                if h == 0 {
                    continue;
                }
                let last = d.query_row(
                    "select t,state from audit where id=? and op in ('start_backup','save') order by num desc limit 1",
                    [id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?)));
                let Ok((t, state)) = last else { continue };
                let delay = if state == "ok" { h * 3600 } else { 300 };
                if now() - t >= delay {
                    let _ = serve(&c, "scheduler", "start_backup", &json!({"id":id}));
                }
            }
        }
    }
}
