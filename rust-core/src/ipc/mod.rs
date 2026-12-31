use std::sync::Arc;
use tokio::sync::Mutex;

pub type GrpcClientInner = Arc<Mutex<GrpcClientImpl>>;

#[derive(Clone)]
pub struct GrpcClientImpl;

impl GrpcClientImpl {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self)
    }
}

pub async fn create_grpc_client() -> anyhow::Result<GrpcClientInner> {
    let client = GrpcClientImpl::new()?;
    Ok(Arc::new(Mutex::new(client)))
}

pub fn create_grpc_client_inner() -> anyhow::Result<GrpcClientInner> {
    let client = GrpcClientImpl::new()?;
    Ok(Arc::new(Mutex::new(client)))
}