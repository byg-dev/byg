//! Closed-loop HTTP tests. There is no address option or long-running server.
//! Bind locally, verify both ends of a single connection, then drop the listener
//! before HTTP parsing or business logic. Only the test client can submit work.
#[cfg(unix)]
mod cluster;
#[cfg(all(test, unix))]
mod interop;
#[cfg(unix)]
mod live;
#[cfg(unix)]
pub(super) use live::Admission;
#[cfg(unix)]
mod postgres;
#[cfg(all(test, unix))]
mod replica;
mod wire;
#[cfg(unix)]
mod worker;

use super::{Method, Report, handler};
use crate::model::{Diagnostic, Result, Type};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use prost_reflect::{DynamicMessage, MessageDescriptor};
use serde_json::{Value as Json, json};
use std::cell::OnceCell;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use wire::Wire;

const TIME_LIMIT: Duration = Duration::from_secs(10);
const MAX_REQUEST: usize = 64 * 1024;
const MAX_RESPONSE: usize = 8 * crate::TEXT_REGION_BYTES;

fn mismatch() -> Diagnostic {
    Diagnostic::new(
        "BYG5005",
        "loopback HTTP exchange disagrees with the API contract or reference result",
    )
}

fn unavailable() -> Diagnostic {
    Diagnostic::new("BYG9010", "could not complete the local HTTP test")
}

// Drop the listener before dispatch. Both peers must belong to this exact
// connection, even if another local client races to the ephemeral port.
async fn pair() -> Result<(TcpStream, TcpStream, String)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let addr = listener.local_addr()?;
    let client = TcpStream::connect(addr).await?;
    let (server, peer) = listener.accept().await?;
    drop(listener);
    if peer != client.local_addr()? || client.peer_addr()? != server.local_addr()? {
        return Err(unavailable());
    }
    Ok((server, client, addr.to_string()))
}

async fn read(body: Incoming, max: usize) -> Result<Bytes> {
    Limited::new(body, max)
        .collect()
        .await
        .map(|b| b.to_bytes())
        .map_err(|_| mismatch())
}

pub(super) struct Case<'a> {
    pub report: &'a Report,
    pub rpc: &'a Method,
    pub path: &'a str,
    pub input: &'a DynamicMessage,
    pub output: &'a MessageDescriptor,
    pub executable: &'a Path,
}

impl Case<'_> {
    pub fn verify(&self, expected: &Result<DynamicMessage>) -> Result<Json> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            tokio::time::timeout(TIME_LIMIT, self.exchange(expected))
                .await
                .map_err(|_| unavailable())?
        })
    }

    async fn exchange(&self, expected: &Result<DynamicMessage>) -> Result<Json> {
        let deadline = Instant::now() + TIME_LIMIT;
        let (server, client, addr) = pair().await?;

        let failure = OnceCell::new();
        let service = service_fn(|request| async {
            self.dispatch(request, deadline).await.map_err(|error| {
                let _ = failure.set(error);
                std::io::Error::other("handler test failed")
            })
        });
        let serve = async {
            hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(server), service)
                .await
                .map_err(|_| unavailable())
        };
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(client))
            .await
            .map_err(|_| unavailable())?;
        let drive = async { connection.await.map_err(|_| unavailable()) };
        let send = async move {
            let mut exchanges = Vec::new();
            for wire in [Wire::Rest, Wire::ConnectJson, Wire::ConnectProto] {
                let request = wire.request(self, &addr)?;
                let response = sender
                    .send_request(request)
                    .await
                    .map_err(|_| unavailable())?;
                let (parts, body) = response.into_parts();
                let bytes = read(body, MAX_RESPONSE).await?;
                exchanges.push(wire.verify(Response::from_parts(parts, bytes), expected)?);
            }
            Ok(json!({"mode":"loopback","version":"HTTP/1.1","exchanges":exchanges}))
        };
        let result = tokio::try_join!(serve, drive, send);
        if let Some(error) = failure.into_inner() {
            return Err(error);
        }
        result.map(|(_, _, evidence)| evidence)
    }

    async fn dispatch(
        &self,
        request: Request<Incoming>,
        deadline: Instant,
    ) -> Result<Response<Full<Bytes>>> {
        let (parts, body) = request.into_parts();
        let bytes = read(body, MAX_REQUEST).await?;
        let (wire, input) = Wire::read(self, &Request::from_parts(parts, bytes))?;
        let call = handler::Call::new(self.report, self.rpc, self.path, &input)?;
        let executable = self.executable.to_owned();
        let output = self.output.clone();
        let result = tokio::task::spawn_blocking(move || {
            let value =
                crate::llvm::execute_until(&executable, &Type::Text, &call.args(), Some(deadline))?;
            call.decode(&output, value.as_str().ok_or_else(mismatch)?)
        })
        .await
        .map_err(|_| unavailable())?;
        match result {
            Ok(message) => wire.success(&message),
            Err(error) => match error.failure {
                Some(failure) => wire.failure(failure),
                None => Err(error),
            },
        }
    }
}
