//! Admission transport shared by the private CLI loop and replica tests.
use super::{MAX_REQUEST, Wire, mismatch, postgres::Provider, read};
use crate::api::{Method, Report, admit};
use crate::failure::Failure;
use crate::model::Result;
use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use prost_reflect::DynamicMessage;
use serde_json::json;
use std::path::Path;

pub(super) struct Worker<'a> {
    report: &'a Report,
    rpc: &'a Method,
    grant: String,
    provider: Provider,
}

impl<'a> Worker<'a> {
    pub async fn open(
        report: &'a Report,
        rpc: &'a Method,
        socket: &Path,
        login: &str,
        grant: String,
        plan: &crate::admission::Plan,
    ) -> Result<Self> {
        let function = admit::provider(plan, rpc)?;
        let provider = Provider::open(socket, login, &function).await?;
        Ok(Self {
            report,
            rpc,
            grant,
            provider,
        })
    }

    pub async fn post(&self, req: Request<Incoming>) -> Result<Response<Full<Bytes>>> {
        let path = req.uri().to_string();
        let media = req
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok());
        let wire = match (path == self.rpc.connect_path, media) {
            (true, Some("application/proto")) => Wire::ConnectProto,
            (true, _) => Wire::ConnectJson,
            _ => Wire::Rest,
        };
        let Some(token) = req.headers().get("authorization") else {
            return wire.failure(Failure::NotAuthenticated);
        };
        if token != self.grant.as_str()
            || req.headers().get_all("authorization").iter().count() != 1
        {
            return wire.failure(Failure::NotAuthorized);
        }
        if req.method() != hyper::Method::POST
            || req.headers().contains_key("content-encoding")
            || req.headers().get_all("content-type").iter().count() != 1
            || (wire != Wire::Rest
                && (req
                    .headers()
                    .get_all("connect-protocol-version")
                    .iter()
                    .count()
                    != 1
                    || req
                        .headers()
                        .get("connect-protocol-version")
                        .is_none_or(|v| v != "1")))
            || (wire != Wire::ConnectProto && media != Some("application/json"))
        {
            return wire.failure(Failure::InvalidInput);
        }
        let Ok(bytes) = read(req.into_body(), MAX_REQUEST).await else {
            return wire.failure(Failure::InvalidInput);
        };
        let binding = if wire == Wire::Rest {
            admit::bind(self.report, &path, &bytes)
        } else {
            admit::connect(self.report, &path, &bytes, wire == Wire::ConnectProto)
        };
        let input = match binding {
            Ok((rpc, input)) if rpc.name == self.rpc.name => input,
            Ok(_) => return wire.failure(Failure::InvalidInput),
            Err(error) if error.failure.is_some() => return wire.diagnostic(&error),
            Err(error) => return Err(error),
        };
        let body = match self.provider.admit(&input).await {
            Ok(Some(time)) => json!({"admitTime":time}),
            Ok(None) => json!({}),
            Err(error) if error.failure.is_some() => return wire.diagnostic(&error),
            Err(error) => return Err(error),
        };
        let desc = self
            .report
            .pool
            .get_message_by_name(&self.rpc.output)
            .ok_or_else(mismatch)?;
        let receipt = DynamicMessage::deserialize(desc, body).map_err(|_| mismatch())?;
        wire.success(&receipt)
    }
}
