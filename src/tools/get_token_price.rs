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
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use tracing::{debug, info};

// Uniswap V2 Pair ABI
sol! {
    #[sol(rpc)]
    contract UniswapV2Pair {
        function getReserves() external view returns (uint112 reserve0, uint112 reserve1, uint32 blockTimestampLast);
        function token0() external view returns (address);
        function token1() external view returns (address);
    }
}

// Uniswap V2 Factory ABI
sol! {
    #[sol(rpc)]
    contract UniswapV2Factory {
        function getPair(address tokenA, address tokenB) external view returns (address pair);
    }
}

// ERC20 ABI for decimals
sol! {
    #[sol(rpc)]
    contract ERC20 {
        function decimals() external view returns (uint8);
        function symbol() external view returns (string);
    }
}

#[derive(Debug, Deserialize)]
struct GetTokenPriceParams {
    token: String, // Address or symbol
    #[serde(default = "default_quote")]
    quote_token: String, // Default to WETH
}

fn default_quote() -> String {
    "WETH".to_string()
}

#[derive(Debug, Serialize)]
struct TokenPriceResult {
    token: String,
    quote_token: String,
    price: String,
    pair_address: Option<String>,
    reserves: Option<ReserveInfo>,
}

#[derive(Debug, Serialize)]
struct ReserveInfo {
    reserve0: String,
    reserve1: String,
    token0: String,
    token1: String,
}

pub struct GetTokenPriceTool {
    eth_client: Arc<EthereumClient>,
    // Mainnet addresses
    known_tokens: HashMap<String, Address>,
    uniswap_v2_factory: Address,
}

impl GetTokenPriceTool {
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

        // Uniswap V2 Factory on Ethereum mainnet
        let uniswap_v2_factory =
            Address::from_str("0x5C69bEe701ef814a2B6a3EDD4B1652CB9cc5aA6f").unwrap();

        Self {
            eth_client,
            known_tokens,
            uniswap_v2_factory,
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

    async fn get_pair_price(
        &self,
        token0: Address,
        token1: Address,
    ) -> Result<TokenPriceResult, McpError> {
        // Get pair address from factory
        let factory = UniswapV2Factory::new(self.uniswap_v2_factory, self.eth_client.provider());

        let pair_address = factory
            .getPair(token0, token1)
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get pair: {}", e)))?
            .pair;

        if pair_address == Address::ZERO {
            return Err(McpError::TokenNotFound(
                "No Uniswap V2 pair found for these tokens".to_string(),
            ));
        }

        debug!("Found pair at: {:?}", pair_address);

        // Get reserves from pair
        let pair = UniswapV2Pair::new(pair_address, self.eth_client.provider());

        let reserves = pair
            .getReserves()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get reserves: {}", e)))?;

        let pair_token0 = pair
            .token0()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get token0: {}", e)))?
            ._0;

        let pair_token1 = pair
            .token1()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get token1: {}", e)))?
            ._0;

        // Get decimals for both tokens
        let token0_contract = ERC20::new(pair_token0, self.eth_client.provider());
        let token1_contract = ERC20::new(pair_token1, self.eth_client.provider());

        let decimals0 = token0_contract
            .decimals()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get decimals: {}", e)))?
            ._0;

        let decimals1 = token1_contract
            .decimals()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get decimals: {}", e)))?
            ._0;

        let symbol0 = token0_contract
            .symbol()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get symbol: {}", e)))?
            ._0;

        let symbol1 = token1_contract
            .symbol()
            .call()
            .await
            .map_err(|e| McpError::ContractError(format!("Failed to get symbol: {}", e)))?
            ._0;

        // Calculate price
        let (reserve0, reserve1) = (U256::from(reserves.reserve0), U256::from(reserves.reserve1));

        // Price = reserve1 / reserve0 (adjusted for decimals)
        let reserve0_decimal = Decimal::from_str(&reserve0.to_string()).unwrap_or(Decimal::ZERO);
        let reserve1_decimal = Decimal::from_str(&reserve1.to_string()).unwrap_or(Decimal::ZERO);

        let decimal_diff = (decimals1 as i32) - (decimals0 as i32);
        let adjustment = Decimal::from(10u64.pow(decimal_diff.unsigned_abs()));

        let price = if pair_token0 == token0 {
            // token0 is the input token
            if decimal_diff >= 0 {
                (reserve1_decimal / reserve0_decimal) / adjustment
            } else {
                (reserve1_decimal / reserve0_decimal) * adjustment
            }
        } else {
            // token1 is the input token
            if decimal_diff >= 0 {
                (reserve0_decimal / reserve1_decimal) * adjustment
            } else {
                (reserve0_decimal / reserve1_decimal) / adjustment
            }
        };

        Ok(TokenPriceResult {
            token: symbol0,
            quote_token: symbol1,
            price: price.to_string(),
            pair_address: Some(format!("{:?}", pair_address)),
            reserves: Some(ReserveInfo {
                reserve0: reserve0.to_string(),
                reserve1: reserve1.to_string(),
                token0: format!("{:?}", pair_token0),
                token1: format!("{:?}", pair_token1),
            }),
        })
    }
}

#[async_trait::async_trait]
impl Tool for GetTokenPriceTool {
    fn name(&self) -> &str {
        "get_token_price"
    }

    fn description(&self) -> &str {
        "Get current token price from Uniswap V2. Supports symbols (WETH, USDC, USDT, DAI, WBTC) or addresses"
    }

    fn input_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "token": {
                    "type": "string",
                    "description": "Token address or symbol (e.g., USDC, 0x...)"
                },
                "quote_token": {
                    "type": "string",
                    "description": "Quote token address or symbol (default: WETH)"
                }
            },
            "required": ["token"]
        })
    }

    async fn execute(&mut self, params: Option<Value>) -> Result<Value, McpError> {
        let params: GetTokenPriceParams = serde_json::from_value(params.unwrap_or(Value::Null))
            .map_err(|e| McpError::InvalidParameters(e.to_string()))?;

        info!("Getting price for token: {}", params.token);

        let token_address = self.resolve_token(&params.token)?;
        let quote_address = self.resolve_token(&params.quote_token)?;

        debug!("Token address: {:?}", token_address);
        debug!("Quote address: {:?}", quote_address);

        let result = self.get_pair_price(token_address, quote_address).await?;

        info!("Price: {} {}/{}", result.price, result.quote_token, result.token);

        Ok(serde_json::to_value(result).unwrap())
    }
}
