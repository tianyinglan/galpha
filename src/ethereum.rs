use alloy::{
    network::EthereumWallet,
    primitives::{Address, U256},
    providers::{Provider, ProviderBuilder},
    signers::local::PrivateKeySigner,
};
use anyhow::Result;
use std::sync::Arc;

pub struct EthereumClient {
    // Use a concrete provider type - we'll discover it from the compiler
    provider: alloy::providers::RootProvider<alloy::transports::http::Http<alloy::transports::http::Client>>,
    wallet: Option<EthereumWallet>,
    chain_id: u64,
}

impl EthereumClient {
    pub async fn new(rpc_url: &str, private_key: Option<&str>) -> Result<Self> {
        let url = rpc_url.parse()?;

        let wallet = if let Some(key) = private_key {
            let signer: PrivateKeySigner = key.parse()?;
            Some(EthereumWallet::from(signer))
        } else {
            None
        };

        // Build provider without fillers to keep the type simple
        let provider = ProviderBuilder::new().on_http(url);

        let chain_id = provider.get_chain_id().await?;

        Ok(Self {
            provider,
            wallet,
            chain_id,
        })
    }

    pub fn provider(&self) -> &alloy::providers::RootProvider<alloy::transports::http::Http<alloy::transports::http::Client>> {
        &self.provider
    }

    pub fn wallet(&self) -> Option<&EthereumWallet> {
        self.wallet.as_ref()
    }

    pub fn chain_id(&self) -> u64 {
        self.chain_id
    }

    pub async fn get_eth_balance(&self, address: Address) -> Result<U256> {
        let balance = self.provider.get_balance(address).await?;
        Ok(balance)
    }

    pub fn wallet_address(&self) -> Option<Address> {
        self.wallet.as_ref().map(|w| w.default_signer().address())
    }
}
