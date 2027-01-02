//! Unary Connect and HTTP/JSON encodings for a single isolated read.
use super::{Case, mismatch};
use crate::api::request;
use crate::failure::Failure;
use crate::model::{Diagnostic, Result};
use connectrpc::{CodecFormat, ConnectError, ErrorCode, ErrorDetail, Protocol};
use connectrpc_types::google::rpc::ErrorInfo;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::header::{CONTENT_TYPE, HOST};
use hyper::{Method, Request, Response, StatusCode};
use prost_reflect::{DynamicMessage, MessageDescriptor, ReflectMessage};
use protox::prost::Message;
use serde_json::{Value as Json, json};

const JSON: &str = "application/json";
const PROTO: &str = "application/proto";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wire {
    Rest,
    ConnectJson,
    ConnectProto,
}

fn json_message(desc: MessageDescriptor, bytes: &[u8]) -> Result<DynamicMessage> {
    let mut decoder = serde_json::Deserializer::from_slice(bytes);
    let value = DynamicMessage::deserialize(desc, &mut decoder).map_err(|_| mismatch())?;
    decoder.end().map_err(|_| mismatch())?;
    Ok(value)
}

fn code(failure: Failure) -> Result<ErrorCode> {
    ErrorCode::from_grpc_code(failure.details().0 as u32).ok_or_else(mismatch)
}

fn connect_detail(reason: &str) -> ErrorDetail {
    ErrorDetail::from_message(
        "google.rpc.ErrorInfo",
        &ErrorInfo {
            domain: crate::failure::DOMAIN.to_owned(),
            reason: reason.into(),
            ..Default::default()
        },
    )
}

impl Wire {
    fn label(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::ConnectJson => "connect-json",
            Self::ConnectProto => "connect-proto",
        }
    }

    fn media(self) -> &'static str {
        if self == Self::ConnectProto {
            PROTO
        } else {
            JSON
        }
    }

    pub(super) fn request(self, case: &Case<'_>, host: &str) -> Result<Request<Full<Bytes>>> {
        let (builder, bytes) = if self == Self::Rest {
            (Request::get(case.path), Bytes::new())
        } else {
            let bytes = if self == Self::ConnectProto {
                case.input.encode_to_vec()
            } else {
                serde_json::to_vec(case.input).map_err(|_| mismatch())?
            };
            (
                Request::post(&case.rpc.connect_path)
                    .header("connect-protocol-version", "1")
                    .header(CONTENT_TYPE, self.media()),
                Bytes::from(bytes),
            )
        };
        builder
            .header(HOST, host)
            .body(Full::new(bytes))
            .map_err(|_| mismatch())
    }

    // Only the paired client is admitted by the listener. Validate the actual
    // request against the selected contract before running the native process.
    pub(super) fn read(
        case: &Case<'_>,
        request: &Request<Bytes>,
    ) -> Result<(Self, DynamicMessage)> {
        let path = request.uri().path();
        if request.headers().contains_key("content-encoding") {
            return Err(mismatch());
        }
        let (wire, input) = if request.method() == Method::GET {
            if !request.body().is_empty() {
                return Err(mismatch());
            }
            let target = request
                .uri()
                .path_and_query()
                .ok_or_else(mismatch)?
                .as_str();
            let (rpc, input) = request::bind(case.report, target)?;
            if rpc.name != case.rpc.name {
                return Err(mismatch());
            }
            (Self::Rest, input)
        } else {
            if request.method() != Method::POST
                || request.uri().query().is_some()
                || path != case.rpc.connect_path
                || request
                    .headers()
                    .get("connect-protocol-version")
                    .is_none_or(|v| v != "1")
            {
                return Err(mismatch());
            }
            let protocol = Protocol::detect(request.headers()).ok_or_else(mismatch)?;
            if protocol.protocol != Protocol::Connect || protocol.is_streaming {
                return Err(mismatch());
            }
            let desc = case.input.descriptor();
            match protocol.codec_format {
                CodecFormat::Json => (Self::ConnectJson, json_message(desc, request.body())?),
                CodecFormat::Proto => (
                    Self::ConnectProto,
                    DynamicMessage::decode(desc, request.body().clone()).map_err(|_| mismatch())?,
                ),
                _ => return Err(mismatch()),
            }
        };
        if &input != case.input {
            return Err(mismatch());
        }
        Ok((wire, input))
    }

    pub(super) fn success(self, message: &DynamicMessage) -> Result<Response<Full<Bytes>>> {
        let bytes = if self == Self::ConnectProto {
            message.encode_to_vec()
        } else {
            serde_json::to_vec(message).map_err(|_| mismatch())?
        };
        Response::builder()
            .header(CONTENT_TYPE, self.media())
            .body(Full::new(bytes.into()))
            .map_err(|_| mismatch())
    }

    pub(super) fn failure(self, failure: Failure) -> Result<Response<Full<Bytes>>> {
        let code = code(failure)?;
        let (_, reason, message) = failure.details();
        let http = code.http_status();
        let body = if self == Self::Rest {
            // AIP-193 uses the HTTP number and the symbolic RPC status here.
            let status = failure.diagnostic().status.ok_or_else(mismatch)?;
            Bytes::from(
                json!({"error":{
                    "code":http.as_u16(),"status":code.as_str().to_ascii_uppercase(),
                    "message":message,"details":status["details"]
                }})
                .to_string(),
            )
        } else {
            ConnectError::new(code, message)
                .with_detail(connect_detail(reason))
                .to_json()
        };
        Response::builder()
            .status(http)
            .header(CONTENT_TYPE, JSON)
            .body(Full::new(body))
            .map_err(|_| mismatch())
    }

    pub(super) fn verify(
        self,
        response: Response<Bytes>,
        expected: &Result<DynamicMessage>,
    ) -> Result<Json> {
        let status = response.status();
        let media = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(mismatch)?;
        let mut evidence =
            json!({"protocol":self.label(),"httpStatus":status.as_u16(),"contentType":media});
        match expected {
            Ok(message) => {
                if status != StatusCode::OK || media != self.media() {
                    return Err(mismatch());
                }
                let actual = if self == Self::ConnectProto {
                    DynamicMessage::decode(message.descriptor(), response.into_body())
                        .map_err(|_| mismatch())?
                } else {
                    json_message(message.descriptor(), response.body())?
                };
                if &actual != message {
                    return Err(mismatch());
                }
            }
            Err(error) => {
                let failure = error.failure.ok_or_else(mismatch)?;
                let code = code(failure)?;
                if status != code.http_status() || media != JSON {
                    return Err(mismatch());
                }
                let body: Json = serde_json::from_slice(response.body()).map_err(|_| mismatch())?;
                self.verify_failure(&body, code, error)?;
                evidence["body"] = body;
            }
        }
        Ok(evidence)
    }

    fn verify_failure(self, body: &Json, code: ErrorCode, expected: &Diagnostic) -> Result<()> {
        let status = expected.status.as_ref().ok_or_else(mismatch)?;
        let valid = if self == Self::Rest {
            let error = &body["error"];
            error["code"] == code.http_status().as_u16()
                && error["status"] == code.as_str().to_ascii_uppercase()
                && error["message"] == status["message"]
                && error["details"] == status["details"]
        } else {
            let reason = status["details"][0]["reason"]
                .as_str()
                .ok_or_else(mismatch)?;
            body["code"] == code.as_str()
                && body["message"] == status["message"]
                && body["details"] == json!([connect_detail(reason)])
        };
        if valid { Ok(()) } else { Err(mismatch()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_status_media_and_body_before_reporting_success() {
        let expected = Err(Failure::NotFound.diagnostic());
        for (code, media, body) in [
            (200, JSON, "{}"),
            (404, PROTO, "{}"),
            (404, JSON, "not JSON"),
            (
                404,
                JSON,
                r#"{"code":"not_found","message":"Check the resource name."}"#,
            ),
            (404, JSON, r#"{"error":{"code":5,"status":"NOT_FOUND"}}"#),
        ] {
            for wire in [Wire::Rest, Wire::ConnectJson, Wire::ConnectProto] {
                let response = Response::builder()
                    .status(code)
                    .header(CONTENT_TYPE, media)
                    .body(Bytes::from_static(body.as_bytes()))
                    .expect("response");
                let error = wire
                    .verify(response, &expected)
                    .expect_err("invalid response");
                assert_eq!(error.id, "BYG5005");
            }
        }
    }

    #[test]
    fn declared_failures_keep_their_http_semantics() {
        for (failure, http) in [
            (Failure::InvalidInput, 400),
            (Failure::NotFound, 404),
            (Failure::AlreadyExists, 409),
            (Failure::NotAvailable, 400),
            (Failure::ServiceUnavailable, 503),
            (Failure::Conflict, 409),
            (Failure::AlreadyCompleted, 400),
            (Failure::QuotaExceeded, 429),
            (Failure::NotAuthorized, 403),
            (Failure::NotAuthenticated, 401),
        ] {
            for wire in [Wire::Rest, Wire::ConnectJson, Wire::ConnectProto] {
                let response = wire.failure(failure).expect("failure");
                assert_eq!(response.status(), http);
                assert_eq!(response.headers()[CONTENT_TYPE], JSON);
            }
        }
    }
}
