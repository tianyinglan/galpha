# Ethereum Trading MCP Server

A Model Context Protocol (MCP) server implementation in Rust that enables AI agents to query balances and execute token swaps on Ethereum.

## Features

- **get_balance**: Query ETH and ERC20 token balances for any address
- **get_token_price**: Get real-time token prices from Uniswap V2
- **swap_tokens**: Simulate token swaps on Uniswap V2 with detailed output estimation

## Technical Stack

- **Rust** with async runtime (tokio)
- **Alloy** - Ethereum library for RPC interactions and smart contract calls
- **JSON-RPC 2.0** - Manual implementation for MCP protocol
- **Uniswap V2** - DEX integration for pricing and swaps
- **Structured logging** via tracing

## Prerequisites

- Rust 1.75+ (2021 edition)
- Access to an Ethereum RPC endpoint (public or private)

## Setup

1. **Clone the repository**

   ```bash
   git clone <repository-url>
   cd galpha
   ```

2. **Install dependencies**

   ```bash
   cargo build
   ```

3. **Configure environment variables**

   ```bash
   cp .env.example .env
   ```

   Edit `.env` and configure:

   - `ETHEREUM_RPC_URL`: Your Ethereum RPC endpoint (default: https://eth.llamarpc.com)
   - `PRIVATE_KEY` (optional): Required for swap simulations. Never commit this!
   - `RUST_LOG` (optional): Logging level (e.g., `galpha=debug,info`)

4. **Run the server**
   ```bash
   cargo run
   ```

## Usage

The MCP server communicates via JSON-RPC 2.0 over stdin/stdout. Here are example requests:

### Initialize

**command:**
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' | cargo run

**Requests:**

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {}
}
```

**Response:**

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocolVersion": "2024-11-05",
    "capabilities": {
      "tools": {}
    },
    "serverInfo": {
      "name": "ethereum-trading-mcp",
      "version": "0.1.0"
    }
  }
}
```

### List Available Tools

**Command**

echo '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}' | cargo run

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "tools/list",
  "params": {}
}
```

**Response:**

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "result": {
    "tools": [
      {
        "name": "get_balance",
        "description": "Query ETH and ERC20 token balances for a given address",
        "inputSchema": {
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
        }
      },
      {
        "name": "get_token_price",
        "description": "Get current token price from Uniswap V2...",
        "inputSchema": { ... }
      },
      {
        "name": "swap_tokens",
        "description": "Simulate a token swap on Uniswap V2...",
        "inputSchema": { ... }
      }
    ]
  }
}
```

### Get Balance

**Command**

**ETH**

echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_balance","arguments":{"address":"0x3fe07f0c213aad8b95102ad480b1bbeddee792b2"}}}' | cargo run
**USDC**
echo '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_balance","arguments":{"address":"0x3fe07f0c213aad8b95102ad480b1bbeddee792b2","token_address":"0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"}}}' | cargo run
**other token**

**Request:**

```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "tools/call",
  "params": {
    "name": "get_balance",
    "arguments": {
      "address": "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045",
      "token_address": "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
    }
  }
}
```

**Response:**

```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\n  \"address\": \"0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045\",\n  \"token_address\": \"0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48\",\n  \"token_symbol\": \"USDC\",\n  \"token_name\": \"USD Coin\",\n  \"balance\": \"1000000\",\n  \"balance_formatted\": \"1.000000\",\n  \"decimals\": 6\n}"
      }
    ]
  }
}
```

### Get Token Price

**Command**

echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_token_price","arguments":{"token":"USDC","quote_token":"WETH"}}}' | cargo run

**USDC/WETH**

echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_token_price","arguments":{"token":"USDC","quote_token":"WETH"}}}' | cargo run

**WBTC/WETH**

echo '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_token_price","arguments":{"token":"WBTC","quote_token":"WETH"}}}' | cargo run

**Request:**

```json
{
  "jsonrpc": "2.0",
  "id": 4,
  "method": "tools/call",
  "params": {
    "name": "get_token_price",
    "arguments": {
      "token": "USDC",
      "quote_token": "WETH"
    }
  }
}
```

### Swap Tokens (Simulation)

**Command**

**ETH->USDC(0.1 ETH)**

echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"swap_tokens","arguments":{"from_token":"ETH","to_token":"USDC","amount":"0.1","slippage_tolerance":0.5}}}' | cargo run

**USDC → ETH (100 USDC)**

echo '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"swap_tokens","arguments":{"from_token":"USDC","to_token":"ETH","amount":"100","slippage_tolerance":0.5}}}' | cargo run

**Request:**

```json
{
  "jsonrpc": "2.0",
  "id": 5,
  "method": "tools/call",
  "params": {
    "name": "swap_tokens",
    "arguments": {
      "from_token": "ETH",
      "to_token": "USDC",
      "amount": "0.1",
      "slippage_tolerance": 0.5
    }
  }
}
```

**Response:**

```json
{
  "jsonrpc": "2.0",
  "id": 5,
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\n  \"from_token\": \"ETH\",\n  \"to_token\": \"USDC\",\n  \"amount_in\": \"100000000000000000\",\n  \"amount_in_formatted\": \"0.1\",\n  \"estimated_amount_out\": \"250000000\",\n  \"estimated_amount_out_formatted\": \"250.0\",\n  \"minimum_amount_out\": \"248750000\",\n  \"minimum_amount_out_formatted\": \"248.75\",\n  \"slippage_tolerance\": 0.5,\n  \"price_impact\": \"0.12%\",\n  \"gas_estimate\": \"150000\",\n  \"transaction_data\": { ... }\n}"
      }
    ]
  }
}
```

## Supported Tokens

The server has built-in support for common tokens (by symbol):

- **WETH**: Wrapped Ether
- **USDC**: USD Coin
- **USDT**: Tether USD
- **DAI**: Dai Stablecoin
- **WBTC**: Wrapped Bitcoin
- **ETH**: Native Ether (for swaps)

You can also use any token by providing its contract address (0x...).

## Design Decisions

1. **Alloy over Ethers-rs**: Used Alloy for better async/await support and more modern Ethereum primitives. The library provides excellent type safety with the `sol!` macro for generating contract bindings.

2. **Manual JSON-RPC Implementation**: Implemented JSON-RPC 2.0 manually instead of using the rmcp SDK to maintain simplicity and have full control over the protocol implementation. This makes the server easier to debug and understand.

3. **Uniswap V2 for Simplicity**: Chose Uniswap V2 over V3 because V2 has a simpler architecture (constant product formula) and is more straightforward to integrate. V2 still has significant liquidity and is battle-tested.

4. **Transaction Simulation Only**: The `swap_tokens` tool constructs real Uniswap transactions and simulates them using `eth_call` to verify they would succeed and estimate gas costs, but never actually executes them on-chain. This is safer for an MCP server that AI agents interact with.

5. **Precision Handling**: Used `rust_decimal` for all financial calculations to avoid floating-point precision issues when dealing with token amounts and prices.

## Architecture

```
src/
├── main.rs           # Entry point, logging setup
├── mcp.rs            # JSON-RPC 2.0 server implementation
├── ethereum.rs       # Ethereum client wrapper
├── errors.rs         # Custom error types
└── tools/
    ├── mod.rs        # Tool registry and trait
    ├── get_balance.rs    # Balance query implementation
    ├── get_token_price.rs  # Price feed from Uniswap V2
    └── swap_tokens.rs    # Swap simulation logic
```

## Known Limitations

1. **Ethereum Mainnet Only**: Currently configured for Ethereum mainnet. Would need adjustments for other networks (testnets, L2s).

2. **Uniswap V2 Only**: Prices and swaps use Uniswap V2. V3 would provide better capital efficiency but requires more complex math (concentrated liquidity).

3. **No Transaction Execution**: Swaps are simulated only. To execute real transactions, additional safety mechanisms and user confirmations would be needed.

4. **Limited Error Context**: Some blockchain errors (e.g., from `eth_call` failures) may not provide detailed context about why a transaction would fail.

5. **No Slippage Protection for Prices**: Token prices are fetched at the time of the request and may change before a hypothetical execution.

6. **Single RPC Endpoint**: No fallback or load balancing across multiple RPC providers. A production system should have redundancy.

## Testing

Run the test suite:

```bash
cargo test
```

The tests demonstrate:

- JSON-RPC request parsing and response formatting
- Error handling for invalid inputs
- Token amount formatting and precision

## Security Considerations

- **Never commit private keys**: The `.env` file should never be committed to version control
- **RPC rate limits**: Public RPC endpoints have rate limits. Consider using a paid provider for production
- **Input validation**: All addresses and amounts are validated before making RPC calls
- **Simulation before execution**: Swaps are always simulated first to catch errors

## License

MIT

## Contributing

Contributions are welcome! Please ensure:

- Code compiles with `cargo build`
- Tests pass with `cargo test`
- New features include appropriate tests
- Code follows Rust conventions and is well-documented
