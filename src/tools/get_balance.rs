use crate::errors::McpError;
use crate::ethereum::EthereumClient;
use crate::tools::Tool;
use alloy::{
    primitives::{Address, U256},
    sol,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::str::FromStr;
use std::sync::Arc;
use tracing::{debug, info};

// ERC20 ABI
sol! {
    #[sol(rpc)]
    contract ERC20 {
        function balanceOf(address account) external view returns (uint256);
        function decimals() external view returns (uint8);
        function symbol() external view returns (string);
        function name() external view returns (string);
    }
}

#[derive(Debug, Deserialize)]
struct GetBalanceParams {
    address: String,
    #[serde(default)]
    token_address: Option<String>,
}

#[derive(Debug, Serialize)]
struct BalanceResult {
    address: String,
    token_address: Option<String>,
    token_symbol: Option<String>,
    token_name: Option<String>,
    balance: String,
    balance_formatted: String,
    decimals: u8,
}

pub struct GetBalanceTool {
    eth_client: Arc<EthereumClient>,
}

impl GetBalanceTool {
    pub fn new(eth_client: Arc<EthereumClient>) -> Self {
        Self { eth_client }
    }

    async fn get_eth_balance(&self, address: Address) -> Result<BalanceResult, McpError> {
        let balance = self
            .eth_client
            .get_eth_balance(address)
            .await
            .map_err(|e| McpError::RpcError(e.to_string()))?;

        let decimals = 18u8;
        let balance_decimal = Self::format_balance(balance, decimals);

        Ok(BalanceResult {
            address: format!("{:?}", address),
            token_address: None,
            token_symbol: Some("ETH".to_string()),
            token_name: Some("Ether".to_string()),
            balance: balance.to_string(),
            balance_formatted: balance_decimal,
            decimals,
        })
    }

    async fn get_token_balance(
        &self,
        address: Address,
        token_address: Address,
    ) -> Result<BalanceResult, McpError> {
        let contract = ERC20::new(token_address, self.eth_client.provider());

        // Get balance
        let balance = contract
            .balanceOf(address)
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get balance: {}", e)))?
            ._0;

        // Get decimals
        let decimals = contract
            .decimals()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get decimals: {}", e)))?
            ._0;

        // Get symbol
        let symbol = contract
            .symbol()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get symbol: {}", e)))?
            ._0;

        // Get name
        let name = contract
            .name()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get name: {}", e)))?
            ._0;

        let balance_formatted = Self::format_balance(balance, decimals);

        Ok(BalanceResult {
            address: format!("{:?}", address),
            token_address: Some(format!("{:?}", token_address)),
            token_symbol: Some(symbol),
            token_name: Some(name),
            balance: balance.to_string(),
            balance_formatted,
            decimals,
        })
    }

    fn format_balance(balance: U256, decimals: u8) -> String {
        let balance_str = balance.to_string();
        let decimal = Decimal::from_str(&balance_str).unwrap_or(Decimal::ZERO);
        let divisor = Decimal::from(10u64.pow(decimals as u32));
        let formatted = decimal / divisor;
        formatted.to_string()
    }
}

#[async_trait::async_trait]
impl Tool for GetBalanceTool {
    fn name(&self) -> &str {
        "get_balance"
    }

    fn description(&self) -> &str {
        "Query ETH and ERC20 token balances for a given address"
    }

    fn input_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "address": {
                    "type": "string",
                    "description": "The wallet address to query (0x...)"
                },
                "token_address": {
                    "type": "string",
                    "description": "Optional ERC20 token contract address. If not provided, returns ETH balance"
                }
            },
            "required": ["address"]
        })
    }

    async fn execute(&mut self, params: Option<Value>) -> Result<Value, McpError> {
        let params: GetBalanceParams = serde_json::from_value(params.unwrap_or(Value::Null))
            .map_err(|e| McpError::InvalidParameters(e.to_string()))?;

        info!("Getting balance for address: {}", params.address);

        let address = Address::from_str(&params.address)
            .map_err(|e| McpError::InvalidAddress(e.to_string()))?;

        let result = if let Some(token_addr) = params.token_address {
            let token_address = Address::from_str(&token_addr)
                .map_err(|e| McpError::InvalidAddress(e.to_string()))?;
            debug!("Querying token balance for: {:?}", token_address);
            self.get_token_balance(address, token_address).await?
        } else {
            debug!("Querying ETH balance");
            self.get_eth_balance(address).await?
        };

        info!(
            "Balance: {} {}",
            result.balance_formatted,
            result.token_symbol.as_ref().unwrap_or(&"".to_string())
        );

        Ok(serde_json::to_value(result).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_balance() {
        // Test formatting with 18 decimals (ETH)
        let balance = U256::from_str("1000000000000000000").unwrap(); // 1 ETH
        let formatted = GetBalanceTool::format_balance(balance, 18);
        assert_eq!(formatted, "1");

        // Test formatting with 6 decimals (USDC)
        let balance = U256::from_str("1000000").unwrap(); // 1 USDC
        let formatted = GetBalanceTool::format_balance(balance, 6);
        assert_eq!(formatted, "1");

        // Test small amount (Decimal may format as "0.5" or "0.50")
        let balance = U256::from_str("500000000000000000").unwrap(); // 0.5 ETH
        let formatted = GetBalanceTool::format_balance(balance, 18);
        assert!(formatted == "0.5" || formatted == "0.50");
    }
}
