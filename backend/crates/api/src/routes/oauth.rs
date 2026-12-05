use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
    Form, Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::state::AppState;

pub fn oauth_router() -> Router<AppState> {
    Router::new()
        .route(
            "/.well-known/oauth-authorization-server",
            get(oauth_metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(protected_resource_metadata),
        )
        .route("/oauth/register", post(dynamic_register))
        .route(
            "/oauth/authorize",
            get(authorize_page).post(authorize_submit),
        )
        .route("/oauth/token", post(token_exchange))
        .route("/oauth/device/code", post(device_code))
}

fn base_host(headers: &HeaderMap) -> String {
    let host = headers
        .get("host")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("localhost:8000");
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("http");
    format!("{}://{}", proto, host)
}

pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex_encode(&digest)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

async fn oauth_metadata(headers: HeaderMap) -> Json<Value> {
    let base = base_host(&headers);
    Json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{}/oauth/authorize", base),
        "token_endpoint": format!("{}/oauth/token", base),
        "registration_endpoint": format!("{}/oauth/register", base),
        "device_authorization_endpoint": format!("{}/oauth/device/code", base),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token", "urn:ietf:params:oauth:grant-type:device_code"],
        "code_challenge_methods_supported": ["S256"],
        "scopes_supported": ["read", "clip", "publish"],
        "token_endpoint_auth_methods_supported": ["none", "client_secret_post"]
    }))
}

async fn protected_resource_metadata(headers: HeaderMap) -> Json<Value> {
    let base = base_host(&headers);
    Json(json!({
        "resource": format!("{}/open/mcp", base),
        "authorization_servers": [base],
        "scopes_supported": ["read", "clip", "publish"],
        "bearer_methods_supported": ["header"]
    }))
}

#[derive(Deserialize)]
struct RegisterReq {
    client_name: Option<String>,
    redirect_uris: Option<Vec<String>>,
}

async fn dynamic_register(
    State(state): State<AppState>,
    Json(req): Json<RegisterReq>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let client_id = format!("framely_cli_{}", Uuid::new_v4().simple());
    let name = req.client_name.unwrap_or_else(|| "MCP Client".to_string());
    let redirects = req
        .redirect_uris
        .unwrap_or_else(|| vec!["http://127.0.0.1/callback".into()]);
    let redirects_json = serde_json::to_string(&redirects).unwrap_or_else(|_| "[]".into());

    sqlx::query("INSERT INTO oauth_clients (client_id, client_name, redirect_uris) VALUES (?,?,?)")
        .bind(&client_id)
        .bind(&name)
        .bind(&redirects_json)
        .execute(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "client_id": client_id,
            "client_name": name,
            "redirect_uris": redirects,
            "token_endpoint_auth_method": "none",
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"]
        })),
    ))
}

#[derive(Deserialize)]
struct AuthorizeQuery {
    client_id: String,
    redirect_uri: String,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    scope: Option<String>,
}

async fn authorize_page(Query(q): Query<AuthorizeQuery>) -> Html<String> {
    let scope = q.scope.unwrap_or_else(|| "read clip".into());
    let st = q.state.unwrap_or_default();
    let cc = q.code_challenge.unwrap_or_default();
    let ccm = q.code_challenge_method.unwrap_or_else(|| "S256".into());

    Html(format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Authorize Agent — Framely</title>
<style>
  body {{ background:#FBF3E4; color:#0B0D0B; font-family:Inter,system-ui,sans-serif; display:flex; align-items:center; justify-content:center; min-height:100vh; margin:0; padding:16px; }}
  .card {{ background:#FBF3E4; border:3px solid #0B0D0B; box-shadow:6px 6px 0 #0B0D0B; max-width:480px; width:100%; padding:28px; }}
  h1 {{ font-size:1.6rem; margin:0 0 12px; }}
  .scope {{ background:#F3E7CF; border:2px solid #0B0D0B; padding:10px 12px; margin:14px 0; font-weight:600; }}
  .btn {{ background:#EB64B6; color:#0B0D0B; border:3px solid #0B0D0B; box-shadow:3px 3px 0 #0B0D0B; padding:12px 20px; font-weight:800; cursor:pointer; font-size:1rem; }}
</style>
</head>
<body>
  <div class="card">
    <h1>Connect agent to Framely</h1>
    <p>Client <strong>{client_id}</strong> requests access to your Framely workspace.</p>
    <div class="scope">Scopes: {scope}</div>
    <form method="post" action="/oauth/authorize">
      <input type="hidden" name="client_id" value="{client_id}" />
      <input type="hidden" name="redirect_uri" value="{redirect_uri}" />
      <input type="hidden" name="state" value="{st}" />
      <input type="hidden" name="code_challenge" value="{cc}" />
      <input type="hidden" name="code_challenge_method" value="{ccm}" />
      <input type="hidden" name="scope" value="{scope}" />
      <button type="submit" class="btn">Approve &amp; Connect</button>
    </form>
  </div>
</body>
</html>"#,
        client_id = html_escape(&q.client_id),
        redirect_uri = html_escape(&q.redirect_uri),
        st = html_escape(&st),
        cc = html_escape(&cc),
        ccm = html_escape(&ccm),
        scope = html_escape(&scope)
    ))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Deserialize)]
struct AuthorizeForm {
    client_id: String,
    redirect_uri: String,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    scope: Option<String>,
}

async fn authorize_submit(
    State(state): State<AppState>,
    Form(form): Form<AuthorizeForm>,
) -> impl IntoResponse {
    let code = format!("fr_code_{}", Uuid::new_v4().simple());
    let expires = (chrono::Utc::now() + chrono::Duration::minutes(10)).to_rfc3339();
    let scope = form.scope.unwrap_or_else(|| "read clip".into());
    let cc = form.code_challenge.unwrap_or_default();
    let ccm = form.code_challenge_method.unwrap_or_else(|| "S256".into());

    sqlx::query(
        "INSERT INTO oauth_codes (code, client_id, redirect_uri, code_challenge, code_challenge_method, scope, expires_at) VALUES (?,?,?,?,?,?,?)",
    )
    .bind(&code)
    .bind(&form.client_id)
    .bind(&form.redirect_uri)
    .bind(&cc)
    .bind(&ccm)
    .bind(&scope)
    .bind(&expires)
    .execute(&state.db)
    .await
    .ok();

    let sep = if form.redirect_uri.contains('?') {
        "&"
    } else {
        "?"
    };
    let mut loc = format!("{}{}code={}", form.redirect_uri, sep, code);
    if let Some(st) = form.state.filter(|s| !s.is_empty()) {
        loc.push_str(&format!("&state={}", st));
    }
    (StatusCode::FOUND, [("location", loc)], "").into_response()
}

#[derive(Deserialize)]
struct TokenForm {
    grant_type: String,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    client_id: Option<String>,
}

async fn token_exchange(
    State(state): State<AppState>,
    Form(form): Form<TokenForm>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if form.grant_type == "refresh_token" {
        let rt = form.refresh_token.unwrap_or_default();
        let rhash = hash_token(&rt);
        let row: Option<(String, String, String)> = sqlx::query_as(
            "SELECT client_id, client_name, scope FROM agent_tokens WHERE refresh_hash = ? AND revoked = 0",
        )
        .bind(&rhash)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
        let Some((client_id, client_name, scope)) = row else {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "invalid_grant"})),
            ));
        };
        let access_token = format!("fr_tok_{}", Uuid::new_v4().simple());
        let new_refresh = format!("fr_ref_{}", Uuid::new_v4().simple());
        sqlx::query(
            "UPDATE agent_tokens SET token_hash = ?, refresh_hash = ?, last_used_at = datetime('now') WHERE refresh_hash = ?",
        )
        .bind(hash_token(&access_token))
        .bind(hash_token(&new_refresh))
        .bind(&rhash)
        .execute(&state.db)
        .await
        .ok();
        let _ = (client_id, client_name);
        return Ok(Json(json!({
            "access_token": access_token,
            "token_type": "Bearer",
            "expires_in": 3600,
            "refresh_token": new_refresh,
            "scope": scope
        })));
    }

    let code = form.code.unwrap_or_default();
    let row: Option<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT client_id, redirect_uri, code_challenge, code_challenge_method, scope FROM oauth_codes WHERE code = ?",
    )
    .bind(&code)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some((client_id, redirect_uri, challenge, method, scope)) = row else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_grant"})),
        ));
    };
    sqlx::query("DELETE FROM oauth_codes WHERE code = ?")
        .bind(&code)
        .execute(&state.db)
        .await
        .ok();

    if let Some(req_redir) = &form.redirect_uri {
        if req_redir != &redirect_uri {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(
                    json!({"error": "invalid_grant", "error_description": "redirect_uri mismatch"}),
                ),
            ));
        }
    }

    if !challenge.is_empty() && method == "S256" {
        let verifier = form.code_verifier.unwrap_or_default();
        let computed = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        if computed != challenge {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(
                    json!({"error": "invalid_grant", "error_description": "PKCE verification failed"}),
                ),
            ));
        }
    }

    let access_token = format!("fr_tok_{}", Uuid::new_v4().simple());
    let refresh_token = format!("fr_ref_{}", Uuid::new_v4().simple());
    let token_id = Uuid::new_v4().to_string();
    let cname = form.client_id.unwrap_or_else(|| client_id.clone());

    sqlx::query(
        "INSERT INTO agent_tokens (id, client_id, client_name, token_hash, refresh_hash, scope, token_type) VALUES (?,?,?,?,?,?, 'oauth')",
    )
    .bind(&token_id)
    .bind(&client_id)
    .bind(&cname)
    .bind(hash_token(&access_token))
    .bind(hash_token(&refresh_token))
    .bind(&scope)
    .execute(&state.db)
    .await
    .ok();

    Ok(Json(json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": 3600,
        "refresh_token": refresh_token,
        "scope": scope
    })))
}

#[derive(Deserialize)]
struct DeviceReq {
    client_id: Option<String>,
    scope: Option<String>,
}

async fn device_code(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<DeviceReq>,
) -> Json<Value> {
    let base = base_host(&headers);
    let device_code = format!("fr_dev_{}", Uuid::new_v4().simple());
    let user_code = format!(
        "FR-{}",
        &Uuid::new_v4().simple().to_string()[..6].to_uppercase()
    );
    let expires = (chrono::Utc::now() + chrono::Duration::minutes(10)).to_rfc3339();
    let cid = req.client_id.unwrap_or_else(|| "local-cli".into());
    let scope = req.scope.unwrap_or_else(|| "read clip".into());

    sqlx::query(
        "INSERT INTO oauth_codes (code, client_id, redirect_uri, code_challenge, code_challenge_method, scope, expires_at) VALUES (?,?,?,?,?,?,?)",
    )
    .bind(&device_code)
    .bind(&cid)
    .bind("urn:ietf:wg:oauth:2.0:oob")
    .bind("")
    .bind("plain")
    .bind(&scope)
    .bind(&expires)
    .execute(&state.db)
    .await
    .ok();

    Json(json!({
        "device_code": device_code,
        "user_code": user_code,
        "verification_uri": format!("{}/oauth/authorize?client_id={}&redirect_uri=urn:ietf:wg:oauth:2.0:oob", base, cid),
        "expires_in": 600,
        "interval": 5
    }))
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentAuthContext {
    pub agent_id: String,
    pub client_name: String,
    pub scope: String,
}

pub async fn resolve_bearer_auth(
    state: &AppState,
    headers: &HeaderMap,
) -> Option<AgentAuthContext> {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok())?;
    let token = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))?
        .trim();
    if token.is_empty() {
        return None;
    }
    let thash = hash_token(token);
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT id, client_name, scope FROM agent_tokens WHERE token_hash = ? AND revoked = 0",
    )
    .bind(&thash)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    if let Some((id, client_name, scope)) = row {
        sqlx::query("UPDATE agent_tokens SET last_used_at = datetime('now') WHERE id = ?")
            .bind(&id)
            .execute(&state.db)
            .await
            .ok();
        return Some(AgentAuthContext {
            agent_id: id,
            client_name,
            scope,
        });
    }
    None
}
