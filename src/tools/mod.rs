mod get_balance;
mod get_token_price;
mod swap_tokens;

use crate::errors::McpError;
use crate::ethereum::EthereumClient;
use anyhow::Result;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub use get_balance::GetBalanceTool;
pub use get_token_price::GetTokenPriceTool;
pub use swap_tokens::SwapTokensTool;

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn input_schema(&self) -> Value;
    async fn execute(&mut self, params: Option<Value>) -> Result<Value, McpError>;
}

pub struct ToolRegistry {
    tools: HashMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new(eth_client: Arc<EthereumClient>) -> Self {
        let mut tools: HashMap<String, Box<dyn Tool>> = HashMap::new();

        tools.insert(
            "get_balance".to_string(),
            Box::new(GetBalanceTool::new(eth_client.clone())),
        );

        tools.insert(
            "get_token_price".to_string(),
            Box::new(GetTokenPriceTool::new(eth_client.clone())),
        );

        tools.insert(
            "swap_tokens".to_string(),
            Box::new(SwapTokensTool::new(eth_client.clone())),
        );

        Self { tools }
    }

    pub fn list_tools(&self) -> Vec<Value> {
        self.tools
            .values()
            .map(|tool| {
                serde_json::json!({
                    "name": tool.name(),
                    "description": tool.description(),
                    "inputSchema": tool.input_schema()
                })
            })
            .collect()
    }

    pub async fn call_tool(&mut self, name: &str, params: Option<Value>) -> Result<Value, McpError> {
        let tool = self.tools.get_mut(name).ok_or_else(|| {
            McpError::InvalidParameters(format!("Tool not found: {}", name))
        })?;

        tool.execute(params).await
    }
}
