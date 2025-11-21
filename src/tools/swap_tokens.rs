use crate::errors::McpError;
use crate::ethereum::EthereumClient;
use crate::tools::Tool;
use alloy::{
    primitives::{Address, U256},
    providers::Provider,
    rpc::types::TransactionRequest,
    sol,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use tracing::{info, warn};

// Uniswap V2 Router ABI
sol! {
    #[sol(rpc)]
    contract UniswapV2Router {
        function swapExactTokensForTokens(
            uint amountIn,
            uint amountOutMin,
            address[] calldata path,
            address to,
            uint deadline
        ) external returns (uint[] memory amounts);

        function swapExactETHForTokens(
            uint amountOutMin,
            address[] calldata path,
            address to,
            uint deadline
        ) external payable returns (uint[] memory amounts);

        function swapExactTokensForETH(
            uint amountIn,
            uint amountOutMin,
            address[] calldata path,
            address to,
            uint deadline
        ) external returns (uint[] memory amounts);

        function getAmountsOut(uint amountIn, address[] calldata path)
            external view returns (uint[] memory amounts);
    }
}

// ERC20 ABI
sol! {
    #[sol(rpc)]
    contract ERC20 {
        function decimals() external view returns (uint8);
        function symbol() external view returns (string);
        function approve(address spender, uint256 amount) external returns (bool);
        function allowance(address owner, address spender) external view returns (uint256);
    }
}

#[derive(Debug, Deserialize)]
struct SwapTokensParams {
    from_token: String,
    to_token: String,
    amount: String,
    #[serde(default = "default_slippage")]
    slippage_tolerance: f64, // percentage (e.g., 0.5 for 0.5%)
}

fn default_slippage() -> f64 {
    0.5
}

#[derive(Debug, Serialize)]
struct SwapSimulationResult {
    from_token: String,
    to_token: String,
    amount_in: String,
    amount_in_formatted: String,
    estimated_amount_out: String,
    estimated_amount_out_formatted: String,
    minimum_amount_out: String,
    minimum_amount_out_formatted: String,
    slippage_tolerance: f64,
    price_impact: String,
    gas_estimate: Option<String>,
    transaction_data: TransactionData,
}

#[derive(Debug, Serialize)]
struct TransactionData {
    to: String,
    from: Option<String>,
    data: String,
    value: String,
}

pub struct SwapTokensTool {
    eth_client: Arc<EthereumClient>,
    known_tokens: HashMap<String, Address>,
    uniswap_v2_router: Address,
}

impl SwapTokensTool {
    pub fn new(eth_client: Arc<EthereumClient>) -> Self {
        let mut known_tokens = HashMap::new();

        // Add known token addresses (Ethereum mainnet)
        known_tokens.insert(
            "WETH".to_string(),
            Address::from_str("0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2").unwrap(),
        );
        known_tokens.insert(
            "USDC".to_string(),
            Address::from_str("0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48").unwrap(),
        );
        known_tokens.insert(
            "USDT".to_string(),
            Address::from_str("0xdAC17F958D2ee523a2206206994597C13D831ec7").unwrap(),
        );
        known_tokens.insert(
            "DAI".to_string(),
            Address::from_str("0x6B175474E89094C44Da98b954EedeAC495271d0F").unwrap(),
        );
        known_tokens.insert(
            "WBTC".to_string(),
            Address::from_str("0x2260FAC5E5542a773Aa44fBCfeDf7C193bc2C599").unwrap(),
        );
        known_tokens.insert(
            "ETH".to_string(),
            Address::ZERO, // Special case for native ETH
        );

        // Uniswap V2 Router on Ethereum mainnet
        let uniswap_v2_router =
            Address::from_str("0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D").unwrap();

        Self {
            eth_client,
            known_tokens,
            uniswap_v2_router,
        }
    }

    fn resolve_token(&self, token: &str) -> Result<Address, McpError> {
        // Check if it's a known symbol
        if let Some(addr) = self.known_tokens.get(&token.to_uppercase()) {
            return Ok(*addr);
        }

        // Try to parse as address
        Address::from_str(token).map_err(|_| McpError::TokenNotFound(token.to_string()))
    }

    fn parse_amount(&self, amount_str: &str, decimals: u8) -> Result<U256, McpError> {
        let decimal = Decimal::from_str(amount_str)
            .map_err(|e| McpError::InvalidParameters(format!("Invalid amount: {}", e)))?;

        let multiplier = Decimal::from(10u64.pow(decimals as u32));
        let amount_with_decimals = decimal * multiplier;

        let amount_int_str = amount_with_decimals
            .to_string()
            .split('.')
            .next()
            .unwrap()
            .to_string();

        U256::from_str(&amount_int_str)
            .map_err(|e| McpError::InvalidParameters(format!("Amount overflow: {}", e)))
    }

    fn format_amount(&self, amount: U256, decimals: u8) -> String {
        let amount_str = amount.to_string();
        let decimal = Decimal::from_str(&amount_str).unwrap_or(Decimal::ZERO);
        let divisor = Decimal::from(10u64.pow(decimals as u32));
        let formatted = decimal / divisor;
        formatted.to_string()
    }

    async fn simulate_swap(
        &self,
        from_token: Address,
        to_token: Address,
        amount_in: U256,
        slippage_tolerance: f64,
    ) -> Result<SwapSimulationResult, McpError> {
        let wallet_address = self
            .eth_client
            .wallet_address()
            .ok_or_else(|| McpError::Internal("No wallet configured".to_string()))?;

        // Get token info
        let is_eth_input = from_token == Address::ZERO;
        let is_eth_output = to_token == Address::ZERO;

        let weth_address = self.known_tokens.get("WETH").unwrap();

        // Build path
        let path = if is_eth_input {
            vec![*weth_address, to_token]
        } else if is_eth_output {
            vec![from_token, *weth_address]
        } else {
            vec![from_token, to_token]
        };

        // Get decimals
        let from_decimals = if is_eth_input {
            18
        } else {
            let token_contract = ERC20::new(from_token, self.eth_client.provider());
            token_contract
                .decimals()
                .call()
                .await
                .map_err(|e| McpError::ContractError(format!("Failed to get decimals: {}", e)))?
                ._0
        };

        let to_decimals = if is_eth_output {
            18
        } else {
            let token_contract = ERC20::new(to_token, self.eth_client.provider());
            token_contract
                .decimals()
                .call()
                .await
                .map_err(|e| McpError::ContractError(format!("Failed to get decimals: {}", e)))?
                ._0
        };

        let from_symbol = if is_eth_input {
            "ETH".to_string()
        } else {
            let token_contract = ERC20::new(from_token, self.eth_client.provider());
            token_contract
                .symbol()
                .call()
                .await
                .map_err(|e| McpError::ContractError(format!("Failed to get symbol: {}", e)))?
                ._0
        };

        let to_symbol = if is_eth_output {
            "ETH".to_string()
        } else {
            let token_contract = ERC20::new(to_token, self.eth_client.provider());
            token_contract
                .symbol()
                .call()
                .await
                .map_err(|e| McpError::ContractError(format!("Failed to get symbol: {}", e)))?
                ._0
        };

        // Get expected output from router
        let router = UniswapV2Router::new(self.uniswap_v2_router, self.eth_client.provider());

        let amounts_out = router
            .getAmountsOut(amount_in, path.clone())
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get amounts out: {}", e)))?
            .amounts;

        let estimated_amount_out = amounts_out
            .last()
            .ok_or_else(|| McpError::Internal("No output amount".to_string()))?;

        // Calculate minimum amount out with slippage
        let slippage_multiplier = Decimal::from_str("1.0").unwrap()
            - Decimal::from_str(&(slippage_tolerance / 100.0).to_string()).unwrap();
        let estimated_decimal =
            Decimal::from_str(&estimated_amount_out.to_string()).unwrap_or(Decimal::ZERO);
        let minimum_decimal = estimated_decimal * slippage_multiplier;
        let minimum_amount_str = minimum_decimal
            .to_string()
            .split('.')
            .next()
            .unwrap()
            .to_string();
        let minimum_amount_out = U256::from_str(&minimum_amount_str).unwrap_or(U256::ZERO);

        // Calculate price impact
        let price_impact = self.calculate_price_impact(&amounts_out);

        // Build transaction
        let deadline = U256::from(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() + 1200); // 20 minutes from now

        let (tx_data, tx_value) = if is_eth_input {
            // ETH -> Token
            let call = router.swapExactETHForTokens(minimum_amount_out, path, wallet_address, deadline);
            (call.calldata().clone(), amount_in)
        } else if is_eth_output {
            // Token -> ETH
            let call = router.swapExactTokensForETH(amount_in, minimum_amount_out, path, wallet_address, deadline);
            (call.calldata().clone(), U256::ZERO)
        } else {
            // Token -> Token
            let call = router.swapExactTokensForTokens(amount_in, minimum_amount_out, path, wallet_address, deadline);
            (call.calldata().clone(), U256::ZERO)
        };

        // Simulate the transaction
        let tx_request = TransactionRequest::default()
            .to(self.uniswap_v2_router)
            .from(wallet_address)
            .input(tx_data.clone().into())
            .value(tx_value);

        let gas_estimate = match self.eth_client.provider().estimate_gas(&tx_request).await {
            Ok(gas) => Some(gas.to_string()),
            Err(e) => {
                warn!("Gas estimation failed: {}", e);
                None
            }
        };

        // Try to simulate with eth_call (this verifies the transaction would succeed)
        let call_result = self.eth_client.provider().call(&tx_request).await;

        if let Err(e) = call_result {
            return Err(McpError::ContractError(format!(
                "Swap simulation failed: {}. This transaction would likely revert on-chain.",
                e
            )));
        }

        info!("Swap simulation successful");

        Ok(SwapSimulationResult {
            from_token: from_symbol,
            to_token: to_symbol,
            amount_in: amount_in.to_string(),
            amount_in_formatted: self.format_amount(amount_in, from_decimals),
            estimated_amount_out: estimated_amount_out.to_string(),
            estimated_amount_out_formatted: self.format_amount(*estimated_amount_out, to_decimals),
            minimum_amount_out: minimum_amount_out.to_string(),
            minimum_amount_out_formatted: self.format_amount(minimum_amount_out, to_decimals),
            slippage_tolerance,
            price_impact,
            gas_estimate,
            transaction_data: TransactionData {
                to: format!("{:?}", self.uniswap_v2_router),
                from: Some(format!("{:?}", wallet_address)),
                data: format!("0x{}", hex::encode(tx_data.to_vec())),
                value: tx_value.to_string(),
            },
        })
    }

    fn calculate_price_impact(&self, amounts: &[U256]) -> String {
        if amounts.len() < 2 {
            return "0".to_string();
        }

        let amount_in = Decimal::from_str(&amounts[0].to_string()).unwrap_or(Decimal::ZERO);
        let amount_out = Decimal::from_str(&amounts[amounts.len() - 1].to_string())
            .unwrap_or(Decimal::ZERO);

        if amount_in == Decimal::ZERO {
            return "0".to_string();
        }

        // Simplified price impact calculation
        let execution_price = amount_out / amount_in;
        let impact = (Decimal::ONE - execution_price).abs() * Decimal::from(100);

        format!("{:.2}%", impact)
    }
}

#[async_trait::async_trait]
impl Tool for SwapTokensTool {
    fn name(&self) -> &str {
        "swap_tokens"
    }

    fn description(&self) -> &str {
        "Simulate a token swap on Uniswap V2. Constructs a real transaction and simulates it using eth_call. Does NOT execute the swap on-chain. Supports ETH, WETH, USDC, USDT, DAI, WBTC or any token address."
    }

    fn input_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "from_token": {
                    "type": "string",
                    "description": "Token to swap from (symbol like ETH/USDC or address 0x...)"
                },
                "to_token": {
                    "type": "string",
                    "description": "Token to swap to (symbol like ETH/USDC or address 0x...)"
                },
                "amount": {
                    "type": "string",
                    "description": "Amount to swap (in token units, e.g., '1.5' for 1.5 ETH)"
                },
                "slippage_tolerance": {
                    "type": "number",
                    "description": "Slippage tolerance in percentage (default: 0.5 for 0.5%)"
                }
            },
            "required": ["from_token", "to_token", "amount"]
        })
    }

    async fn execute(&mut self, params: Option<Value>) -> Result<Value, McpError> {
        let params: SwapTokensParams = serde_json::from_value(params.unwrap_or(Value::Null))
            .map_err(|e| McpError::InvalidParameters(e.to_string()))?;

        info!(
            "Simulating swap: {} {} -> {}",
            params.amount, params.from_token, params.to_token
        );

        let from_token = self.resolve_token(&params.from_token)?;
        let to_token = self.resolve_token(&params.to_token)?;

        // Get decimals for from_token to parse amount
        let from_decimals = if from_token == Address::ZERO {
            18
        } else {
            let token_contract = ERC20::new(from_token, self.eth_client.provider());
            token_contract
                .decimals()
                .call()
                .await
                .map_err(|e| McpError::ContractError(format!("Failed to get decimals: {}", e)))?
                ._0
        };

        let amount_in = self.parse_amount(&params.amount, from_decimals)?;

        let result = self
            .simulate_swap(from_token, to_token, amount_in, params.slippage_tolerance)
            .await?;

        info!(
            "Estimated output: {} {}",
            result.estimated_amount_out_formatted, result.to_token
        );

        Ok(serde_json::to_value(result).unwrap())
    }
}
