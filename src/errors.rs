use thiserror::Error;

#[derive(Error, Debug)]
pub enum McpError {
    #[error("Invalid parameters: {0}")]
    InvalidParameters(String),

    #[error("Ethereum RPC error: {0}")]
    RpcError(String),

    #[error("Contract call failed: {0}")]
    ContractError(String),

    #[error("Token not found: {0}")]
    TokenNotFound(String),

    #[error("Insufficient balance")]
    InsufficientBalance,

    #[error("Slippage tolerance exceeded")]
    SlippageExceeded,

    #[error("Invalid address: {0}")]
    InvalidAddress(String),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl McpError {
    pub fn to_json_error(&self, id: Option<serde_json::Value>) -> serde_json::Value {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": self.error_code(),
                "message": self.to_string(),
            }
        })
    }

    fn error_code(&self) -> i32 {
        match self {
            McpError::InvalidParameters(_) => -32602,
            McpError::RpcError(_) => -32001,
            McpError::ContractError(_) => -32002,
            McpError::TokenNotFound(_) => -32003,
            McpError::InsufficientBalance => -32004,
            McpError::SlippageExceeded => -32005,
            McpError::InvalidAddress(_) => -32006,
            McpError::Internal(_) => -32603,
        }
    }
}
