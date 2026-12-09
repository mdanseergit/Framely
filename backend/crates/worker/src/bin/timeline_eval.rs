use novaclip_worker::pipeline::timeline::{
    apply_batch, canonical_timeline_hash, extract_error_code, Timeline, TimelineOp,
    MAX_OPS_PER_BATCH,
};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};

#[derive(Deserialize)]
struct EvalRequest {
    initial: Timeline,
    ops: Vec<TimelineOp>,
    expected_revision: Option<i64>,
    #[serde(default)]
    undo_after: bool,
}

#[derive(Serialize)]
struct EvalResponse {
    ok: bool,
    hash: Option<String>,
    per_op_hashes: Vec<String>,
    undo_hash: Option<String>,
    err_code: Option<String>,
    err_msg: Option<String>,
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else { break };
        if line.trim().is_empty() {
            continue;
        }
        let req: EvalRequest = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string(&EvalResponse {
                        ok: false,
                        hash: None,
                        per_op_hashes: Vec::new(),
                        undo_hash: None,
                        err_code: Some("E_PARSE".into()),
                        err_msg: Some(e.to_string()),
                    })
                    .unwrap()
                );
                let _ = out.flush();
                continue;
            }
        };

        let mut doc = req.initial;
        if req.ops.len() > MAX_OPS_PER_BATCH {
            let msg = format!(
                "[E_LIMIT_EXCEEDED] Too many ops in single request ({} > {})",
                req.ops.len(),
                MAX_OPS_PER_BATCH
            );
            let _ = writeln!(
                out,
                "{}",
                serde_json::to_string(&EvalResponse {
                    ok: false,
                    hash: None,
                    per_op_hashes: Vec::new(),
                    undo_hash: None,
                    err_code: Some("E_LIMIT_EXCEEDED".into()),
                    err_msg: Some(msg),
                })
                .unwrap()
            );
            let _ = out.flush();
            continue;
        }
        let mut per_op_hashes = Vec::with_capacity(req.ops.len());
        let mut inv_stack: Vec<Vec<TimelineOp>> = Vec::with_capacity(req.ops.len());
        let mut failed: Option<(String, String)> = None;

        for (idx, op) in req.ops.into_iter().enumerate() {
            let exp = if idx == 0 {
                req.expected_revision
            } else {
                Some(doc.revision)
            };
            match apply_batch(&mut doc, exp, vec![op]) {
                Ok(batch) => {
                    per_op_hashes.push(canonical_timeline_hash(&doc));
                    inv_stack.push(batch.inverse_ops);
                }
                Err(e) => {
                    let msg = e.to_string();
                    failed = Some((extract_error_code(&msg).to_string(), msg));
                    break;
                }
            }
        }

        if let Some((code, msg)) = failed {
            let _ = writeln!(
                out,
                "{}",
                serde_json::to_string(&EvalResponse {
                    ok: false,
                    hash: None,
                    per_op_hashes,
                    undo_hash: None,
                    err_code: Some(code),
                    err_msg: Some(msg),
                })
                .unwrap()
            );
            let _ = out.flush();
            continue;
        }

        let final_hash = canonical_timeline_hash(&doc);
        let undo_hash = if req.undo_after {
            while let Some(invs) = inv_stack.pop() {
                let rev = doc.revision;
                if let Err(e) = apply_batch(&mut doc, Some(rev), invs) {
                    let msg = e.to_string();
                    failed = Some((extract_error_code(&msg).to_string(), msg));
                    break;
                }
            }
            if let Some((code, msg)) = failed {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string(&EvalResponse {
                        ok: false,
                        hash: Some(final_hash),
                        per_op_hashes,
                        undo_hash: None,
                        err_code: Some(code),
                        err_msg: Some(msg),
                    })
                    .unwrap()
                );
                let _ = out.flush();
                continue;
            }
            Some(canonical_timeline_hash(&doc))
        } else {
            None
        };

        let _ = writeln!(
            out,
            "{}",
            serde_json::to_string(&EvalResponse {
                ok: true,
                hash: Some(final_hash),
                per_op_hashes,
                undo_hash,
                err_code: None,
                err_msg: None,
            })
            .unwrap()
        );
        let _ = out.flush();
    }
    let _ = out.flush();
}
