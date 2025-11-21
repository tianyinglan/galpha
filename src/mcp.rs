use crate::ethereum::EthereumClient;
use crate::tools::ToolRegistry;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, error, info};

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    id: Option<serde_json::Value>,
    method: String,
    params: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: String,
    id: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

pub struct McpServer {
    eth_client: Arc<EthereumClient>,
    tool_registry: Arc<Mutex<ToolRegistry>>,
}

impl McpServer {
    pub async fn new() -> Result<Self> {
        let rpc_url = std::env::var("ETHEREUM_RPC_URL")
            .unwrap_or_else(|_| "https://eth.llamarpc.com".to_string());

        let private_key = std::env::var("PRIVATE_KEY").ok();

        info!("Connecting to Ethereum RPC: {}", rpc_url);
        let eth_client = Arc::new(EthereumClient::new(&rpc_url, private_key.as_deref()).await?);

        info!("Connected to chain ID: {}", eth_client.chain_id());
        if let Some(addr) = eth_client.wallet_address() {
            info!("Wallet address: {:?}", addr);
        }

        let tool_registry = Arc::new(Mutex::new(ToolRegistry::new(eth_client.clone())));

        Ok(Self {
            eth_client,
            tool_registry,
        })
    }

    pub async fn run(&self) -> Result<()> {
        info!("MCP Server started. Listening for JSON-RPC requests on stdin...");

        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout();

        for line in stdin.lock().lines() {
            let line = line?;
            debug!("Received request: {}", line);

            let response = self.handle_request(&line).await;
            let response_str = serde_json::to_string(&response)?;

            writeln!(stdout, "{}", response_str)?;
            stdout.flush()?;
        }

        Ok(())
    }

    async fn handle_request(&self, request: &str) -> JsonRpcResponse {
        let req: JsonRpcRequest = match serde_json::from_str(request) {
            Ok(r) => r,
            Err(e) => {
                return JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id: None,
                    result: None,
                    error: Some(JsonRpcError {
                        code: -32700,
                        message: format!("Parse error: {}", e),
                    }),
                };
            }
        };

        if req.jsonrpc != "2.0" {
            return JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: None,
                error: Some(JsonRpcError {
                    code: -32600,
                    message: "Invalid Request: jsonrpc must be '2.0'".to_string(),
                }),
            };
        }

        match req.method.as_str() {
            "initialize" => self.handle_initialize(req.id).await,
            "tools/list" => self.handle_tools_list(req.id).await,
            "tools/call" => self.handle_tool_call(req.id, req.params).await,
            _ => JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: None,
                error: Some(JsonRpcError {
                    code: -32601,
                    message: format!("Method not found: {}", req.method),
                }),
            },
        }
    }

    async fn handle_initialize(&self, id: Option<serde_json::Value>) -> JsonRpcResponse {
        JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "ethereum-trading-mcp",
                    "version": "0.1.0"
                }
            })),
            error: None,
        }
    }

    async fn handle_tools_list(&self, id: Option<serde_json::Value>) -> JsonRpcResponse {
        let registry = self.tool_registry.lock().await;
        let tools = registry.list_tools();

        JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(serde_json::json!({
                "tools": tools
            })),
            error: None,
        }
    }

    async fn handle_tool_call(
        &self,
        id: Option<serde_json::Value>,
        params: Option<serde_json::Value>,
    ) -> JsonRpcResponse {
        let params = match params {
            Some(p) => p,
            None => {
                return JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id,
                    result: None,
                    error: Some(JsonRpcError {
                        code: -32602,
                        message: "Invalid params: missing parameters".to_string(),
                    }),
                };
            }
        };

        let tool_name = match params.get("name").and_then(|v| v.as_str()) {
            Some(name) => name,
            None => {
                return JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id,
                    result: None,
                    error: Some(JsonRpcError {
                        code: -32602,
                        message: "Invalid params: missing 'name' field".to_string(),
                    }),
                };
            }
        };

        let arguments = params.get("arguments").cloned();

        let mut registry = self.tool_registry.lock().await;
        match registry.call_tool(tool_name, arguments).await {
            Ok(result) => JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: Some(serde_json::json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&result).unwrap_or_else(|_| "{}".to_string())
                    }]
                })),
                error: None,
            },
            Err(e) => {
                error!("Tool call error: {}", e);
                JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id,
                    result: None,
                    error: Some(JsonRpcError {
                        code: -32000,
                        message: e.to_string(),
                    }),
                }
            }
        }
    }
}
