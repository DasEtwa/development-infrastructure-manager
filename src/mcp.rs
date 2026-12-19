use super::*;
use std::io::BufRead;
pub fn run() -> Result<()> {
    let addr = std::env::var("DIM_HUB")?;
    ensure!(address(&addr)?.ip().is_loopback());
    let token = secret("DIM_MCP")?;
    let mut tools = vec![];
    for name in [
        "list_computers",
        "get_computer_status",
        "list_projects",
        "get_project_status",
        "list_repositories",
        "get_repository_status",
        "list_backup_jobs",
        "start_backup",
        "get_backup_status",
        "verify_backup",
        "list_snapshots",
        "get_storage_usage",
    ] {
        let (schema, desc) = match name {
            "list_repositories" => (
                json!({"page":{"type":"integer","minimum":1}}),
                "GitHub repositories, 100 per page",
            ),
            "get_repository_status" => (json!({"repo":{"type":"string"}}), "GitHub owner/name"),
            "get_computer_status" | "get_storage_usage" => (
                json!({"id":{"type":"string"}}),
                "Computer ID from list_computers",
            ),
            x if x.starts_with("list_") && x != "list_snapshots" => {
                (json!({}), "List registered resources")
            }
            _ => (
                json!({"id":{"type":"string"}}),
                "Job ID from list_backup_jobs. start_backup and verify_backup queue work.",
            ),
        };
        let required = if name == "list_repositories" {
            vec![]
        } else {
            schema.as_object().unwrap().keys().collect()
        };
        tools.push(json!({"name":name,"description":desc,"inputSchema":{"type":"object","properties":schema,"required":required,"additionalProperties":false}}))
    }
    for line in std::io::stdin().lock().lines() {
        let Ok(q) = serde_json::from_str::<V>(&line?) else {
            continue;
        };
        if q.get("id").is_none() {
            continue;
        }
        let mut out = json!({"id":q["id"],"jsonrpc":"2.0"});
        let p = &q["params"];
        out["result"] = match q["method"].as_str().unwrap_or("") {
            "initialize" => {
                json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"dim","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools":tools}),
            "tools/call" if tools.iter().any(|t| t["name"] == p["name"]) => {
                let r = post(
                    &addr,
                    &token,
                    p["name"].as_str().unwrap(),
                    &p["arguments"],
                    600,
                );
                json!({"isError":r.is_err(),"content":[{"type":"text","text":r.map(|v|v.to_string()).unwrap_or("Unavailable or denied".into())}]})
            }
            _ => {
                out["error"] = json!({"code":-32601,"message":"Unknown method or tool"});
                V::Null
            }
        };
        if out.get("error").is_some() {
            out.as_object_mut().unwrap().remove("result");
        }
        println!("{out}");
    }
    Ok(())
}
