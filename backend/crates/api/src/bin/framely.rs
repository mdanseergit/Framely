use novaclip_worker::pipeline::ingest::{run_doctor, LinkAccessOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let sub = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    let json_mode = args.iter().any(|a| a == "--json");

    match sub {
        "doctor" => {
            let opts = LinkAccessOptions {
                temp_dir: std::env::var("TEMP_DIR").unwrap_or_else(|_| "temp".into()),
                source_height: 1080,
                max_duration_seconds: 14_400,
                ..Default::default()
            };
            let report = run_doctor(&opts).await;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Framely Doctor: {}", if report.healthy { "HEALTHY" } else { "NEEDS ATTENTION" });
                for c in &report.checks {
                    println!("  [{}] {}: {}", c.status, c.name, c.detail);
                    if let Some(fix) = &c.fix {
                        println!("         fix: {}", fix);
                    }
                }
            }
            if !report.healthy {
                std::process::exit(1);
            }
        }
        _ => {
            println!("Usage: framely doctor [--json]");
        }
    }
    Ok(())
}
