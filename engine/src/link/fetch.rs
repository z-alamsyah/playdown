//! A file of a Member, or the list of a folder there, for a phone that asked the
//! Master with `GET`. It has a line of its own: how the Member answers, then the
//! file as it is, in pieces that are read as fast as the phone takes them.

use super::*;
use axum::body::{Body, HttpBody};
use axum::http::{header, StatusCode};
use axum::response::Response;
use futures_util::stream::unfold;

/// The list of a large folder takes its time.
const BEGINS_WITHIN: Duration = Duration::from_secs(60);
/// A Member that is there reads from its disk.
const GOES_ON_WITHIN: Duration = Duration::from_secs(30);

/// What a phone has to know besides the file: the same words here and there.
const HEADERS: [(&str, header::HeaderName); 2] =
    [("range", header::CONTENT_RANGE), ("tag", header::ETAG)];

/// The Member's end.
pub async fn answer(mut wire: Wire, res: Response) {
    let (head, body) = res.into_parts();
    let text = |name| head.headers.get(name).and_then(|value| value.to_str().ok());
    let length = text(&header::CONTENT_LENGTH).and_then(|length| length.parse().ok());
    let mut said = json!({
        "status": head.status.as_u16(),
        "length": length.or_else(|| body.size_hint().exact()),
    });
    for (word, name) in &HEADERS {
        said[*word] = json!(text(name));
    }
    if say(&mut wire, said).await.is_err() {
        return;
    }
    let mut body = body.into_data_stream();
    // Broken off, it is too short, and the phone sees that.
    while let Some(Ok(mut data)) = body.next().await {
        while !data.is_empty() {
            let piece = data.split_to(data.len().min(PIECE));
            if wire.feed(Message::Binary(piece)).await.is_err() {
                return;
            }
        }
    }
    let _ = tokio::time::timeout(ANSWERS_WITHIN, wire.close(None)).await;
}

/// The Master's end. What kind of thing it is, is not the Member's to say: a
/// browser takes it for something of this computer.
pub async fn receive(mut wire: Wire) -> Option<Response> {
    let head = tokio::time::timeout(BEGINS_WITHIN, hear(&mut wire)).await;
    let head = head.ok()??;
    let status = u16::try_from(head["status"].as_u64()?).ok()?;
    let status = StatusCode::from_u16(status).ok()?;
    let length = head["length"].as_u64()?;
    let mut res = Response::builder()
        .status(status)
        .header(header::CONTENT_LENGTH, length);
    for (word, name) in HEADERS {
        if let Some(value) = head[word].as_str() {
            res = res.header(name, value);
        }
    }
    let body = unfold(Some((wire, length)), |at| async {
        let (mut wire, left) = at?;
        if left == 0 {
            return None;
        }
        let next = async {
            loop {
                match wire.next().await {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    Some(Ok(Message::Binary(piece))) if piece.len() as u64 <= left => {
                        return Some(piece);
                    }
                    _ => return None,
                }
            }
        };
        let next = tokio::time::timeout(GOES_ON_WITHIN, next).await;
        let Ok(Some(piece)) = next else {
            let broken = std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
            return Some((Err(broken), None));
        };
        let left = left - piece.len() as u64;
        Some((Ok(piece), Some((wire, left))))
    });
    res.body(Body::from_stream(body)).ok()
}
